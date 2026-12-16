"""Check essential reading paths without pinning the wording or section order."""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]


def prose(page):
    text = (ROOT / page).read_text(encoding="utf-8")
    return re.sub(r"<!--.*?-->|^```.*?^```[ \t]*$", "", text, flags=re.S | re.M)


class DocumentationTests(unittest.TestCase):
    def test_world_and_first_run(self):
        routes = {
            "README.md": ("docs/world.md", "docs/getting-started.md"),
            "AGENTS.md": ("docs/status.md", "docs/verification.md"),
            "START_HERE.md": ("docs/development.md", "docs/architecture.md"),
        }
        for page, destinations in routes.items():
            links = re.findall(r"(?<!!)\[[^]\n]+\]\(([^)\s#]+)(?:#[^)]*)?\)", prose(page))
            for target in destinations:
                with self.subTest(page=page, target=target):
                    self.assertIn(target, links)
                    self.assertTrue((ROOT / target).is_file(), target)


if __name__ == "__main__":
    unittest.main()
