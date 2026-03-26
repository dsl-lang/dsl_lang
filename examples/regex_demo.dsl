## Demo: core.regex — Regular expressions (RE2-compatible, linear time)

let log_line = "2026-03-26 14:30:05 ERROR user@example.com failed login from 192.168.1.42"

# --- Match / search ---
show("Contains date: " + to_string(regex_match("\\d{4}-\\d{2}-\\d{2}", log_line)))
show("First IP:      " + regex_search("\\d+\\.\\d+\\.\\d+\\.\\d+", log_line))
show("Log level:     " + regex_search("(INFO|WARN|ERROR|DEBUG)", log_line))

# --- Find all ---
let numbers = regex_find_all("\\d+", log_line)
show("All numbers in line: " + to_string(numbers))

let words = regex_find_all("[A-Za-z]+", "hello world foo bar")
show("Words: " + to_string(words))

# --- Capture groups ---
let email_parts = regex_groups("([\\w.]+)@([\\w.]+)", log_line)
show("Email user:   " + email_parts[0])
show("Email domain: " + email_parts[1])

# --- Replace ---
let cleaned = regex_replace_all("\\d+\\.\\d+\\.\\d+\\.\\d+", log_line, "[REDACTED_IP]")
show("Redacted log: " + cleaned)

# --- Split ---
let csv_row = "Alice,30,Data Scientist,New York"
let fields = regex_split(",", csv_row)
show("Name:  " + fields[0])
show("Age:   " + fields[1])
show("Role:  " + fields[2])
show("City:  " + fields[3])

# --- Practical: extract all URLs from text ---
let text = "Visit https://example.com or http://data.org for more info"
let urls = regex_find_all("https?://[\\w./]+", text)
show("URLs found: " + to_string(urls))
