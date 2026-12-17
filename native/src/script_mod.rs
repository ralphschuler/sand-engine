//! An opt-in Rhai runtime. Scripts receive only a JSON event and can propose
//! namespaced values. The caller, not the script, owns all host side effects.
use rhai::{CallFnOptions, Dynamic, Engine, EvalAltResult, NativeCallContext, Position, Scope, AST};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_SCRIPT_BYTES: usize = 32 * 1024;
const MAX_MANIFEST_BYTES: usize = 16 * 1024;
const MAX_EVENT_BYTES: usize = 16 * 1024;
const MAX_TOTAL_SCRIPT_BYTES: usize = 128 * 1024;
const MAX_HANDLERS: usize = 32;
const MAX_OPERATIONS: u64 = 10_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    id: String,
    events: BTreeMap<String, Handler>,
    settings: Option<String>,
    #[serde(default)]
    capabilities: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Handler {
    file: String,
    function: String,
}

struct Binding {
    ast: AST,
    function: String,
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct ScriptWrite {
    pub key: String,
    pub value: Value,
}

pub struct ScriptMod {
    id: String,
    engine: Engine,
    events: BTreeMap<String, Binding>,
    settings: Value,
    read_time: bool,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 48
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}

fn event_name(s: &str) -> bool {
    s.len() <= 120 && s.split('.').count() >= 2 && s.split('.').all(slug)
}

fn function_name(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 48
        && (b[0].is_ascii_alphabetic() || b[0] == b'_')
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

pub(crate) fn read_scoped(root: &Path, relative: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let mut at = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(part) = component else {
            return Err(invalid("paths must be relative to the mod root"));
        };
        at.push(part);
        if fs::symlink_metadata(&at)?.file_type().is_symlink() {
            return Err(invalid("symlinks are not allowed in script packages"));
        }
    }
    let at = at.canonicalize()?;
    if !at.starts_with(root) || !at.is_file() {
        return Err(invalid("expected a regular file inside the mod"));
    }
    let mut bytes = Vec::new();
    File::open(at)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(invalid("mod file exceeds byte limit"));
    }
    Ok(bytes)
}

fn settings_file(root: &Path, path: &str) -> io::Result<Vec<u8>> {
    let relative = Path::new(path);
    if relative.extension().and_then(|ext| ext.to_str()) != Some("json")
        || path.contains(['\\', ':'])
        || relative == Path::new("mod.json")
    {
        return Err(invalid(
            "mod.json settings must name a separate relative JSON file",
        ));
    }
    read_scoped(root, relative, MAX_EVENT_BYTES).map_err(|e| scoped_error(path, e))
}

fn scoped_error(name: &str, err: impl std::fmt::Display) -> io::Error {
    invalid(format!("{name}: {err}"))
}

fn shape(value: &Value, depth: u8) -> bool {
    if depth > 8 {
        return false;
    }
    match value {
        Value::Array(values) => values.len() <= 64 && values.iter().all(|v| shape(v, depth + 1)),
        Value::Object(entries) => {
            entries.len() <= 64
                && entries
                    .iter()
                    .all(|(k, v)| k.len() <= 128 && shape(v, depth + 1))
        }
        Value::String(s) => s.len() <= 4096,
        _ => true,
    }
}

/// Signed UTC seconds, rounded down, including on systems set before 1970.
pub(crate) fn system_unix_seconds() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_secs()).unwrap_or(i64::MAX),
        Err(error) => {
            let duration = error.duration();
            let seconds = i128::from(duration.as_secs()) + i128::from(duration.subsec_nanos() != 0);
            i64::try_from(-seconds).unwrap_or(i64::MIN)
        }
    }
}

fn sandbox(read_time: bool) -> Engine {
    let mut engine = Engine::new();
    engine
        .set_max_operations(MAX_OPERATIONS)
        .set_max_call_levels(16)
        .set_max_expr_depths(32, 16)
        .set_max_variables(64)
        .set_max_array_size(64)
        .set_max_map_size(64)
        .set_max_string_size(4096);
    // The Rhai library itself is built without modules or time. The only
    // clock exposed here reads the current dispatch's immutable native tag.
    for symbol in ["import", "export", "eval", "print", "debug"] {
        engine.disable_symbol(symbol);
    }
    engine.on_print(|_| {}).on_debug(|_, _, _| {});
    if read_time {
        engine.register_fn(
            "unix_seconds",
            |context: NativeCallContext| -> Result<i64, Box<EvalAltResult>> {
                context.tag().and_then(|tag| tag.as_int().ok()).ok_or_else(|| {
                    Box::new(EvalAltResult::ErrorRuntime(
                        "no time was provided for this dispatch".into(),
                        Position::NONE,
                    ))
                })
            },
        );
    }
    engine
}

impl ScriptMod {
    pub fn load(home: &Path) -> io::Result<Self> {
        Self::load_with_time_policy(home, true)
    }

    pub(crate) fn load_for_contact_rules(home: &Path) -> io::Result<Self> {
        Self::load_with_time_policy(home, false)
    }

    fn load_with_time_policy(home: &Path, allow_time: bool) -> io::Result<Self> {
        let root = home.canonicalize()?;
        let file = Path::new("mod.json");
        let text = read_scoped(&root, file, MAX_MANIFEST_BYTES)
            .map_err(|e| scoped_error("mod.json", e))?;
        let manifest: Manifest =
            serde_json::from_slice(&text).map_err(|e| scoped_error("mod.json", e))?;
        if manifest.version != 2
            || !slug(&manifest.id)
            || manifest.id == "core"
            || manifest.events.is_empty()
            || manifest.events.len() > MAX_HANDLERS
        {
            return Err(invalid(
                "mod.json: invalid mod version, ID or handler count",
            ));
        }
        let mut read_time = false;
        for capability in &manifest.capabilities {
            match capability.as_str() {
                "time.read" if !allow_time => {
                    return Err(invalid("mod.json: time.read is not available in Core contact scripts"));
                }
                "time.read" if !read_time => read_time = true,
                "time.read" => return Err(invalid("mod.json: duplicate capability time.read")),
                other => return Err(invalid(format!("mod.json: unknown capability {other}"))),
            }
        }
        let settings = if let Some(path) = manifest.settings.as_deref() {
            let value: Value = serde_json::from_slice(&settings_file(&root, path)?)
                .map_err(|e| scoped_error(path, e))?;
            if !value.is_object() || !shape(&value, 0) {
                return Err(scoped_error(
                    path,
                    "settings must be an object within structural limits",
                ));
            }
            value
        } else {
            json!({})
        };
        let engine = sandbox(read_time);
        let mut events = BTreeMap::new();
        let mut compiled = BTreeMap::<String, AST>::new();
        let mut total = 0;
        for (event, handler) in manifest.events {
            let path = Path::new(&handler.file);
            if !event_name(&event)
                || !function_name(&handler.function)
                || !handler.file.starts_with("scripts/")
                || path.extension().and_then(|x| x.to_str()) != Some("rhai")
                || handler.file.contains(['\\', ':'])
            {
                return Err(invalid(format!("mod.json: invalid handler {event}")));
            }
            if !compiled.contains_key(&handler.file) {
                let bytes = read_scoped(&root, path, MAX_SCRIPT_BYTES)
                    .map_err(|e| scoped_error(&handler.file, e))?;
                total += bytes.len();
                if total > MAX_TOTAL_SCRIPT_BYTES {
                    return Err(invalid("total mod scripts exceed 128 KiB"));
                }
                let source =
                    std::str::from_utf8(&bytes).map_err(|e| scoped_error(&handler.file, e))?;
                let ast = engine
                    .compile(source)
                    .map_err(|e| scoped_error(&handler.file, e))?;
                compiled.insert(handler.file.clone(), ast);
            }
            let ast = &compiled[&handler.file];
            if !ast
                .iter_functions()
                .any(|f| f.name == handler.function && f.params.len() == 1)
            {
                return Err(invalid(format!(
                    "mod.json: {event} has no one-argument function {} in {}",
                    handler.function, handler.file
                )));
            }
            events.insert(
                event,
                Binding {
                    ast: ast.clone(),
                    function: handler.function,
                },
            );
        }
        Ok(Self {
            id: manifest.id,
            engine,
            events,
            settings,
            read_time,
        })
    }

    pub(crate) fn hash_files(root: &Path, writer: &mut impl std::hash::Hasher) -> io::Result<()> {
        use std::{collections::BTreeSet, hash::Hash};
        let raw = read_scoped(root, Path::new("mod.json"), MAX_MANIFEST_BYTES)?;
        raw.hash(writer);
        let manifest: Manifest =
            serde_json::from_slice(&raw).map_err(|e| scoped_error("mod.json", e))?;
        if manifest.events.len() > MAX_HANDLERS {
            return Err(invalid("mod.json: too many handlers"));
        }
        if let Some(path) = manifest.settings.as_deref() {
            path.hash(writer);
            settings_file(root, path)?.hash(writer);
        }
        let paths: BTreeSet<_> = manifest
            .events
            .values()
            .map(|handler| &handler.file)
            .collect();
        let mut total = 0;
        for file in paths {
            let path = Path::new(file);
            if !file.starts_with("scripts/")
                || path.extension().and_then(|x| x.to_str()) != Some("rhai")
                || file.contains(['\\', ':'])
            {
                return Err(invalid("mod.json: invalid script path"));
            }
            let data =
                read_scoped(root, path, MAX_SCRIPT_BYTES).map_err(|e| scoped_error(file, e))?;
            total += data.len();
            if total > MAX_TOTAL_SCRIPT_BYTES {
                return Err(invalid("total mod scripts exceed 128 KiB"));
            }
            file.hash(writer);
            data.hash(writer);
        }
        Ok(())
    }

    pub(crate) fn has_event(&self, event: &str) -> bool {
        self.events.contains_key(event)
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// The caller can keep using this instance if candidate validation fails.
    pub fn try_reload(&mut self, home: &Path) -> io::Result<()> {
        let candidate = Self::load(home)?;
        if candidate.id != self.id {
            return Err(invalid("refusing to change an active mod's ID"));
        }
        *self = candidate;
        Ok(())
    }

    pub fn dispatch(&self, event: &str, input: Value) -> io::Result<Vec<ScriptWrite>> {
        self.dispatch_inner(event, input, None)
    }

    /// Replay one event against a provided clock without altering process state.
    pub fn dispatch_at(
        &self,
        event: &str,
        input: Value,
        unix_seconds: i64,
    ) -> io::Result<Vec<ScriptWrite>> {
        self.dispatch_inner(event, input, Some(unix_seconds))
    }

    fn dispatch_inner(
        &self,
        event: &str,
        input: Value,
        unix_seconds: Option<i64>,
    ) -> io::Result<Vec<ScriptWrite>> {
        let Some(binding) = self.events.get(event) else {
            return Ok(Vec::new());
        };
        if !shape(&input, 0) || serde_json::to_vec(&input)?.len() > MAX_EVENT_BYTES {
            return Err(invalid("script event exceeds structural limits"));
        }
        let data = rhai::serde::to_dynamic(
            json!({ "name": event, "input": input, "settings": &self.settings }),
        )
        .map_err(|e| scoped_error(event, e))?;
        let mut options = CallFnOptions::new().eval_ast(false);
        if self.read_time {
            options = options.with_tag(unix_seconds.unwrap_or_else(system_unix_seconds));
        }
        let value = self
            .engine
            .call_fn_with_options::<Dynamic>(
                options,
                &mut Scope::new(),
                &binding.ast,
                &binding.function,
                (data,),
            )
            .map_err(|e| scoped_error(event, e))?;
        let output: Value =
            rhai::serde::from_dynamic(&value).map_err(|e| scoped_error(event, e))?;
        if !shape(&output, 0) || serde_json::to_vec(&output)?.len() > MAX_EVENT_BYTES {
            return Err(invalid("script output exceeds structural limits"));
        }
        let Value::Object(entries) = output else {
            return Err(invalid("handler must return a map of mod-owned keys"));
        };
        entries
            .into_iter()
            .map(|(key, value)| {
                if !key
                    .split_once(':')
                    .is_some_and(|(owner, field)| owner == self.id && slug(field))
                {
                    return Err(invalid(format!(
                        "script tried to write outside its namespace: {key}"
                    )));
                }
                Ok(ScriptWrite { key, value })
            })
            .collect()
    }
}
