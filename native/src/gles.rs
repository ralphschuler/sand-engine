// EGL pbuffer, GLES 2.0. No window ownership. A single thread keeps this
// private context current and reads the shaded frame back for presentation.
use libloading::Library;
use std::ffi::{c_void, CStr, CString};
use std::ptr::null_mut;
type P = *mut c_void;
type I = i32;
type U = u32;
macro_rules! sym{
($lib:expr,$name:ident,$($ty:tt)*)=>{*$lib.get::<unsafe extern "C" fn $($ty)*>(concat!(stringify!($name),"\0").as_bytes()).ok()?};
}
pub struct Device {
    egl: Library,
    gl: Library,
    display: P,
    context: P,
    surface: P,
    time: I,
    w: usize,
    h: usize,
}
impl Device {
    pub fn new(w: usize, h: usize) -> Option<Self> {
        unsafe {
            let egl = Library::new("libEGL.so.1").ok()?;
            let gl = Library::new("libGLESv2.so.2").ok()?;
            let display = sym!(egl,eglGetDisplay,(P)->P)(null_mut());
            if display.is_null()
                || sym!(egl,eglInitialize,(P,*mut I,*mut I)->U)(display, null_mut(), null_mut())
                    == 0
            {
                return None;
            }
            let mut d = Self {
                egl,
                gl,
                display,
                context: null_mut(),
                surface: null_mut(),
                time: 0,
                w,
                h,
            };
            let e = &d.egl;
            let g = &d.gl;
            let mut config = null_mut();
            let mut count = 0;
            let attrs = [
                0x3033, 1, 0x3040, 4, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3038,
            ];
            if sym!(e,eglChooseConfig,(P,*const I,*mut P,I,*mut I)->U)(
                display,
                attrs.as_ptr(),
                &mut config,
                1,
                &mut count,
            ) == 0
                || count == 0
            {
                return None;
            }
            d.surface = sym!(e,eglCreatePbufferSurface,(P,P,*const I)->P)(
                display,
                config,
                [0x3057, w as I, 0x3056, h as I, 0x3038].as_ptr(),
            );
            d.context = sym!(e,eglCreateContext,(P,P,P,*const I)->P)(
                display,
                config,
                null_mut(),
                [0x3098, 2, 0x3038].as_ptr(),
            );
            if d.context.is_null()
                || d.surface.is_null()
                || sym!(e,eglMakeCurrent,(P,P,P,P)->U)(display, d.surface, d.surface, d.context)
                    == 0
            {
                return None;
            }
            let renderer = sym!(g,glGetString,(U)->*const std::ffi::c_char)(0x1f01);
            if renderer.is_null() {
                return None;
            }
            let name = CStr::from_ptr(renderer).to_string_lossy();
            eprintln!("GLES renderer {name}");
            if ["llvmpipe", "softpipe", "swrast", "SwiftShader"]
                .iter()
                .any(|s| name.contains(s))
            {
                return None;
            }
            let program = sym!(g,glCreateProgram,()->U)();
            for (kind, text) in [
                (
                    0x8b31,
                    "attribute vec2 pos;void main(){gl_Position=vec4(pos,0.,1.);}",
                ),
                (0x8b30, include_str!("light.frag")),
            ] {
                let shader = sym!(g,glCreateShader,(U)->U)(kind);
                let source = CString::new(text).ok()?;
                sym!(
                    g,
                    glShaderSource,
                    (U, I, *const *const std::ffi::c_char, *const I)
                )(shader, 1, &source.as_ptr(), std::ptr::null());
                sym!(g, glCompileShader, (U))(shader);
                let mut ok = 0;
                sym!(g, glGetShaderiv, (U, U, *mut I))(shader, 0x8b81, &mut ok);
                if ok == 0 {
                    return None;
                }
                sym!(g, glAttachShader, (U, U))(program, shader);
            }
            sym!(g, glBindAttribLocation, (U, U, *const std::ffi::c_char))(
                program,
                0,
                c"pos".as_ptr(),
            );
            sym!(g, glLinkProgram, (U))(program);
            let mut ok = 0;
            sym!(g, glGetProgramiv, (U, U, *mut I))(program, 0x8b82, &mut ok);
            if ok == 0 {
                return None;
            }
            sym!(g, glUseProgram, (U))(program);
            let loc = sym!(g,glGetUniformLocation,(U,*const std::ffi::c_char)->I);
            d.time = loc(program, c"time".as_ptr());
            sym!(g, glUniform2f, (I, f32, f32))(
                loc(program, c"pixel".as_ptr()),
                1. / w as f32,
                1. / h as f32,
            );
            let mut tex = 0;
            sym!(g, glGenTextures, (I, *mut U))(1, &mut tex);
            sym!(g, glBindTexture, (U, U))(3553, tex);
            for (p, v) in [(10241, 9728), (10240, 9728), (10242, 33071), (10243, 33071)] {
                sym!(g, glTexParameteri, (U, U, I))(3553, p, v)
            }
            sym!(g, glTexImage2D, (U, I, I, I, I, I, U, U, *const c_void))(
                3553,
                0,
                6408,
                w as I,
                h as I,
                0,
                6408,
                5121,
                std::ptr::null(),
            );
            sym!(g, glViewport, (I, I, I, I))(0, 0, w as I, h as I);
            sym!(g, glEnableVertexAttribArray, (U))(0);
            Some(d)
        }
    }
    pub fn run(&self, p: &mut [u32], w: usize, h: usize, tick: u64) -> f64 {
        assert_eq!((w, h, p.len()), (self.w, self.h, self.w * self.h));
        self.render(p, tick).map_or(-1., |_| 0.)
    }
    fn render(&self, p: &mut [u32], tick: u64) -> Option<()> {
        unsafe {
            let g = &self.gl;
            static V: [f32; 6] = [-1., -1., 3., -1., -1., 3.];
            sym!(g, glVertexAttribPointer, (U, I, U, u8, I, *const c_void))(
                0,
                2,
                5126,
                0,
                0,
                V.as_ptr().cast(),
            );
            sym!(g, glUniform1f, (I, f32))(self.time, (tick % 60000) as f32 * 0.1);
            sym!(g, glTexSubImage2D, (U, I, I, I, I, I, U, U, *const c_void))(
                3553,
                0,
                0,
                0,
                self.w as I,
                self.h as I,
                6408,
                5121,
                p.as_ptr().cast(),
            );
            sym!(g, glDrawArrays, (U, I, I))(4, 0, 3);
            sym!(g, glReadPixels, (I, I, I, I, U, U, P))(
                0,
                0,
                self.w as I,
                self.h as I,
                6408,
                5121,
                p.as_mut_ptr().cast(),
            );
            if sym!(g,glGetError,()->U)() != 0 {
                return None;
            }
            for v in p {
                *v &= 0xffffff
            }
            Some(())
        }
    }
    fn close(&self) -> Option<()> {
        unsafe {
            let e = &self.egl;
            let d = self.display;
            sym!(e,eglMakeCurrent,(P,P,P,P)->U)(d, null_mut(), null_mut(), null_mut());
            if !self.context.is_null() {
                sym!(e,eglDestroyContext,(P,P)->U)(d, self.context);
            }
            if !self.surface.is_null() {
                sym!(e,eglDestroySurface,(P,P)->U)(d, self.surface);
            }
            sym!(e,eglTerminate,(P)->U)(d);
            Some(())
        }
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        let _ = self.close();
    }
}
