## Demo for core.datetime — date/time utilities similar to Python's datetime module
import "core.datetime"

# Current time
let now_str   = dt_now()
let today_str = dt_today()
show("Now:   {now_str}")
show("Today: {today_str}")

# Parse a date string into a Unix timestamp (seconds since 1970-01-01)
let ts = dt_parse("2024-06-15")
show("Parsed 2024-06-15 -> timestamp: {ts}")

# Extract components from a timestamp
show("Year:    {dt_year(ts)}")
show("Month:   {dt_month(ts)}")
show("Day:     {dt_day(ts)}")
show("Weekday: {dt_weekday(ts)}")   # 0=Mon, 6=Sun

# Parse a full datetime
let ts2 = dt_parse("2024-06-15T14:30:00Z")
show("With time: {ts2}")
show("Hour:   {dt_hour(ts2)}")
show("Minute: {dt_minute(ts2)}")
show("Second: {dt_second(ts2)}")

# Arithmetic
let next_week = dt_add_days(ts, 7)
show("7 days later: {dt_from_timestamp(next_week)}")

let last_month = dt_sub_days(ts, 30)
show("30 days ago:  {dt_from_timestamp(last_month)}")

let plus2h = dt_add_hours(ts2, 2)
show("+2 hours: {dt_from_timestamp(plus2h)}")

# Difference
let ts_start = dt_parse("2024-01-01")
let ts_end   = dt_parse("2024-12-31")
show("Days in 2024 (approx): {dt_diff_days(ts_start, ts_end)}")
show("Seconds between:       {dt_diff_secs(ts_start, ts_end)}")

# Formatting
show("Formatted: {dt_format(ts, "%Y/%m/%d")}")
show("Formatted: {dt_format(ts2, "%d-%m-%Y %H:%M")}")

# Leap year check
show("2024 leap year? {dt_is_leap_year(2024)}")
show("2023 leap year? {dt_is_leap_year(2023)}")
show("2000 leap year? {dt_is_leap_year(2000)}")

# Days in month
show("Days in Feb 2024: {dt_days_in_month(2024, 2)}")
show("Days in Feb 2023: {dt_days_in_month(2023, 2)}")
show("Days in Jul 2024: {dt_days_in_month(2024, 7)}")
