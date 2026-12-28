# rappel-config

The config file, `config.kdl`, and the reader over its nodes (vision 6.1,
15). The root `AGENTS.md` applies; these invariants add to it.

- The only IO is reading the file that the caller names. No threads, and no
  workspace crate (vision 6.2).
- No type of the `kdl` crate crosses the public API, so that the format
  stays inside this crate.
- `path` follows the XDG Base Directory spec: `$XDG_CONFIG_HOME`, or else
  `$HOME/.config`, and a variable that holds no absolute path counts as
  unset ([spec](https://specifications.freedesktop.org/basedir/latest/)).
- `Config::load` gives no config for a missing file, also where a
  directory on its path is a file, so that a caller can tell it from an
  empty one. `Error` means only that the file exists and cannot be read.
  Anything wrong inside it is a `Problem`, and the setting reads as `None`,
  so the caller keeps its default. A file that is not UTF-8 or does not
  parse reads as empty, with a problem per error, and `Config::parsed`
  tells it from an empty file. `Config::read` does the same, but gives the
  cause of the failure in place of a log, for a command that prints it.
- Every problem names its place: the line, counted as KDL counts newlines,
  with CRLF as one
  ([spec](https://github.com/kdl-org/kdl/blob/89c1087d5e7f530de328f18b6a0fad54ca8ea227/draft-marchan-kdl2.md#L903-L920)),
  and the column, counted in characters from 1, without the byte order
  mark.
- A group is every node of its name, in the order of the file. Its
  settings are its properties and its child nodes with one argument, no
  properties and no children but an empty block. Of two with the same name
  the later one in the file is kept, and the earlier one gets a problem
  that names the place of the one kept. A kept value that is wrong reads as
  `None`, not as the value before it.
- A name that the user gives is a value and never the name of a node, as in
  `theme "my-nord"`. `Group::named_groups` gives every group of one kind
  with its name, which is the one argument of its node. A name takes ASCII
  letters, digits, `-` and `_` alone, so that a command can print it as it
  is and a shell needs no quotes for it. A group with another name gets a
  problem and is left out. Of two with the same name the later one in the
  file is kept whole, and the earlier one gets a problem.
- `Value::parsed` reads a string that the caller's parser accepts, and
  reports any other value at its place as the typed readers do, so that a
  crate can check a string that only it understands.
- `Value::report` reports a problem at the place of a value that its
  reader took, so that a caller can refuse a value for what it is beside
  another, such as a level not above the one before it.
- `Group::holds_value` tells whether the later of the nodes and properties
  of a name holds one value, so that a caller can read a name that takes
  either a value or settings as a setting or as a group.
- `Group::nodes` reads every node of a name that may repeat, such as a
  key binding, in the order of the file. A `Node` gives its values, its
  child nodes and its place, and reports a problem at its place, so that
  the caller checks what the node holds. A property of such a node is
  reported as a name that is not a setting.
- `Config::problems` lists each problem once, in the order of the file, so
  that a setting read twice is reported once.
- `Config::problems` also reports every node and property that no reader
  asked for as a group or a setting, as a name that is not a setting. A
  group that no reader asked for is reported alone, without what it holds.
  So the caller takes the problems once every crate has read its settings.
- Tests read fixture files under `tests/fixtures`. Text that a fixture
  would hide, such as CRLF lines or a byte that is not UTF-8, is parsed
  from bytes in the test.
