## Demo: core.stats advanced — Percentiles, hypothesis testing, bootstrap CI

let data = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]

# --- Descriptive statistics ---
show("mean:     " + to_string(mean(data)))
show("median:   " + to_string(median(data)))
show("std_dev:  " + to_string(std_dev(data)))
show("IQR:      " + to_string(iqr(data)))
show("mode:     " + to_string(mode_val(data)))

show("P25:      " + to_string(percentile(data, 25.0)))
show("P75:      " + to_string(percentile(data, 75.0)))
show("P95:      " + to_string(percentile(data, 95.0)))

show("skewness: " + to_string(skewness(data)))
show("kurtosis: " + to_string(kurtosis(data)))

# --- Correlation and covariance ---
let x = [1.0, 2.0, 3.0, 4.0, 5.0]
let y = [2.0, 4.0, 5.0, 4.0, 5.0]
show("correlation(x, y): " + to_string(correlation(x, y)))
show("covariance(x, y):  " + to_string(covariance(x, y)))

# --- Hypothesis testing ---
# One-sample t-test: is the mean of data equal to 5?
let test_result = ttest_1samp(data, 5.0)
show("t-test vs mu=5: t=" + to_string(test_result[0]) + ", p=" + to_string(test_result[1]))

# Two-sample t-test: compare two groups
let group_a = [2.1, 2.5, 2.3, 2.7, 2.4]
let group_b = [5.1, 5.5, 5.3, 5.7, 5.4]
let ind_test = ttest_ind(group_a, group_b)
show("Independent t-test: t=" + to_string(ind_test[0]) + ", p=" + to_string(ind_test[1]))

# --- Bootstrap confidence interval ---
# 95% CI for the mean of data, 2000 bootstrap iterations
random_seed(42)
let ci = bootstrap_ci(data, 2000, 0.95)
show("Bootstrap 95% CI for mean: [" + to_string(ci[0]) + ", " + to_string(ci[1]) + "]")
