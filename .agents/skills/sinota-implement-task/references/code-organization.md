# Code Organization

- Keep implementation files focused and under approximately 500 lines.
- Extract cohesive functionality into submodules instead of growing monolithic
  files.
- Put tests in separate files under a `tests/` subdirectory or the established
  neighboring test-module structure.
- Name focused test files `<category>_tests.rs` where that convention is already
  used.
- Use `use super::super::*;` when a test module needs parent-module items and the
  existing module depth matches that import.
- Match neighboring module boundaries and imports; do not reorganize unrelated
  code to satisfy a task.
