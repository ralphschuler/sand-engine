import pathlib
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]

class WorkflowContract(unittest.TestCase):
    def test_workspace_and_actions_receive_dependabot_updates_on_next(self):
        data = (ROOT / '.github/dependabot.yml').read_text()
        for ecosystem in ('cargo', 'github-actions'):
            self.assertIn(f'package-ecosystem: "{ecosystem}"', data)
        self.assertEqual(data.count('target-branch: "next"'), 2)

    def test_cache_is_keyed_by_target_toolchain_and_lockfile_and_excludes_releases(self):
        data = (ROOT / '.github/workflows/release.yml').read_text()
        for value in ('actions/cache@', 'hashFiles(\'**/Cargo.lock\')', 'matrix.target', 'env.RUST_TOOLCHAIN', 'target/', '~/.cargo/registry', '~/.cargo/git'):
            self.assertIn(value, data)
        self.assertIn("github.ref_type != 'tag'", data)
        self.assertIn("branches: ['next']", data)
        self.assertIn("github.ref_type == 'tag'", data)

if __name__ == '__main__':
    unittest.main()
