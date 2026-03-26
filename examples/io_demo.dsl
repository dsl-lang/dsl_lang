## Demo: core.io — File system and path operations

# --- Path utilities ---
let p = path_join("/data", "experiments", "run_001.csv")
show("Joined path: " + p)

let base = path_basename("/models/bert_finetune.pt")
show("Basename: " + base)

let stem = path_stem("/models/bert_finetune.pt")
show("Stem (no ext): " + stem)

let ext = path_ext("/models/bert_finetune.pt")
show("Extension: " + ext)

let parent = path_dirname("/data/raw/dataset.csv")
show("Parent dir: " + parent)

# --- Environment ---
let cwd = env_cwd()
show("Current directory: " + cwd)

let home = env_home()
show("Home directory: " + home)

# --- Write / Read / Delete workflow ---
let tmp = path_join("/tmp", "dsl_io_demo.txt")
file_write(tmp, "# DSL-Lang IO demo\nline1\nline2\n")
show("File exists after write: " + to_string(file_exists(tmp)))

let content = file_read(tmp)
show("File content:\n" + content)

let sz = file_size(tmp)
show("File size (bytes): " + to_string(sz))

# Append a line
file_append(tmp, "line3\n")
let content2 = file_read(tmp)
show("After append:\n" + content2)

# Cleanup
file_delete(tmp)
show("File exists after delete: " + to_string(file_exists(tmp)))

# --- Directory listing ---
let is_dir = path_is_dir("/tmp")
show("/tmp is a directory: " + to_string(is_dir))
