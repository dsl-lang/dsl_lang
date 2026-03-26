## Demo: core.crypto — Hashing, encoding, and UUID generation

# --- Hashing ---
let data = "Hello, DSL-Lang!"

let h256 = sha256(data)
show("SHA-256: " + h256)
show("SHA-256 length (hex chars): " + to_string(len(h256)))  # always 64

let h512 = sha512(data)
show("SHA-512 length (hex chars): " + to_string(len(h512)))  # always 128

let h_md5 = md5(data)
show("MD5: " + h_md5)

# Dataset integrity check: verify a downloaded file matches expected hash
let expected = sha256("training_data_v2.csv")
let actual   = sha256("training_data_v2.csv")
show("File integrity OK: " + to_string(expected == actual))

# --- Base64 encoding ---
let token = "user:secret_api_key"
let encoded = base64_encode(token)
show("Base64 encoded: " + encoded)

let decoded = base64_decode(encoded)
show("Base64 decoded: " + decoded)
show("Roundtrip OK: " + to_string(decoded == token))

# --- Hex encoding ---
let binary_data = "DSL"
let hexed = hex_encode(binary_data)
show("Hex encoded: " + hexed)

let unhexed = hex_decode(hexed)
show("Hex decoded: " + unhexed)

# --- UUID generation for experiment tracking ---
random_seed(42)
let run_id_1 = uuid_v4()
let run_id_2 = uuid_v4()

show("Run 1 ID: " + run_id_1)
show("Run 2 ID: " + run_id_2)
show("IDs are unique: " + to_string(run_id_1 != run_id_2))
show("UUID format length: " + to_string(len(run_id_1)))  # always 36
