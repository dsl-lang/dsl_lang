# DSL-Lang core.data Demo
# Loading and working with CSV, JSON, and Excel files

import "core.data"

# ── CSV ──────────────────────────────────────────────────────────────────
show("=== CSV ===")
let csv = read_csv("data/students.csv")

show(df_shape(csv))           # [rows, cols]
show(df_head(csv, 3))         # first 3 rows

let names  = df_column(csv, "name")
let scores = df_column(csv, "score")
show(names)
show(scores)

write_csv(csv, "data/students_out.csv")

# ── JSON ─────────────────────────────────────────────────────────────────
show("=== JSON ===")
let jdata = read_json("data/products.json")

show(df_shape(jdata))
show(df_column(jdata, "name"))
show(df_column(jdata, "price"))

write_json(jdata, "data/products_out.json")

# ── Excel ────────────────────────────────────────────────────────────────
show("=== Excel ===")
let xl = read_excel("data/sales.xlsx")

show(df_shape(xl))
show(df_head(xl, 5))
show(df_column(xl, "revenue"))
