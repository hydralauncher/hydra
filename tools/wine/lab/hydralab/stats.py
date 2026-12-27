"""Comparing two runners on one number, without fooling ourselves.

One run of a program is one observation, however many times it repeated its work
inside. Times are compared as logarithms, so a difference is a ratio.

  faster / slower  Welch's 99% interval for the ratio leaves out 1, the
                   Mann-Whitney test agrees after correcting for how many numbers
                   were compared (Benjamini-Hochberg, 5%), and the difference is
                   at least 3%
  same             Welch's 95% interval lies within 5% either way
  unclear          anything else: the runs don't settle it
  too few          under 5 runs of either

"Unclear" is not "same". Only "same" and "faster" count towards parity."""

import math
from functools import lru_cache
from statistics import mean, median, variance

FEWEST_RUNS = 5
SMALLEST_DIFFERENCE = 0.03
SAME_WITHIN = 0.05
FALSE_DISCOVERIES = 0.05


def beta_fraction(a, b, x):
    tiny = 1e-300
    c, d = 1.0, 1.0 - (a + b) * x / (a + 1)
    d = 1.0 / (d if abs(d) > tiny else tiny)
    total = d
    for m in range(1, 400):
        for step in (m * (b - m) * x / ((a + 2 * m - 1) * (a + 2 * m)), -(a + m) * (a + b + m) * x / ((a + 2 * m) * (a + 2 * m + 1))):
            d = 1.0 + step * d
            d = 1.0 / (d if abs(d) > tiny else tiny)
            c = 1.0 + step / c
            c = c if abs(c) > tiny else tiny
            total *= d * c
        if abs(d * c - 1.0) < 1e-14:
            break
    return total


def beta_share(a, b, x):
    """The regularized incomplete beta function."""
    if x <= 0 or x >= 1:
        return 0.0 if x <= 0 else 1.0
    front = math.exp(math.lgamma(a + b) - math.lgamma(a) - math.lgamma(b) + a * math.log(x) + b * math.log(1 - x))
    if x < (a + 1) / (a + b + 2):
        return front * beta_fraction(a, b, x) / a
    return 1 - front * beta_fraction(b, a, 1 - x) / b


def t_quantile(probability, freedom):
    """The two-sided critical value of Student's t."""
    low, high = 0.0, 1e6
    for _ in range(200):
        middle = (low + high) / 2
        outside = beta_share(freedom / 2, 0.5, freedom / (freedom + middle * middle))
        low, high = (middle, high) if outside > 1 - probability else (low, middle)
    return (low + high) / 2


def ratio_interval(ours, theirs, confidence):
    """Welch's interval for ours/theirs, from logarithms."""
    a, b = [math.log(value) for value in ours], [math.log(value) for value in theirs]
    va, vb = variance(a) / len(a), variance(b) / len(b)
    centre, spread = mean(a) - mean(b), va + vb
    if spread == 0:
        return math.exp(centre), math.exp(centre)
    freedom = spread ** 2 / (va ** 2 / (len(a) - 1) + vb ** 2 / (len(b) - 1))
    reach = t_quantile(confidence, freedom) * math.sqrt(spread)
    return math.exp(centre - reach), math.exp(centre + reach)


@lru_cache(maxsize=None)
def rank_ways(n, m, u):
    """In how many orders of n and m values the U statistic is u."""
    if u < 0 or u > n * m:
        return 0
    if n == 0 or m == 0:
        return 1 if u == 0 else 0
    return rank_ways(n - 1, m, u - m) + rank_ways(n, m - 1, u)


def mann_whitney(ours, theirs):
    """The two-sided p-value: exact without ties, the normal approximation with."""
    n, m = len(ours), len(theirs)
    u = sum((x > y) + 0.5 * (x == y) for x in ours for y in theirs)
    values = sorted(ours + theirs)
    if len(set(values)) == n + m and n * m <= 900:
        least = int(min(u, n * m - u))
        return min(1.0, 2 * sum(rank_ways(n, m, k) for k in range(least + 1)) / math.comb(n + m, n))
    total = n + m
    ties = sum(values.count(value) ** 3 - values.count(value) for value in set(values))
    deviation = math.sqrt(n * m / 12 * ((total + 1) - ties / (total * (total - 1))))
    if deviation == 0:
        return 1.0
    z = max(0.0, abs(u - n * m / 2) - 0.5) / deviation
    return math.erfc(z / math.sqrt(2))


def discoveries(p_values):
    """Which p-values stay significant after Benjamini-Hochberg."""
    order = sorted(range(len(p_values)), key=lambda index: p_values[index])
    last = max((rank for rank, index in enumerate(order, 1) if p_values[index] <= FALSE_DISCOVERIES * rank / len(order)), default=0)
    kept = set(order[:last])
    return [index in kept for index in range(len(p_values))]


def summary(values):
    """Median, range and the coefficient of variation of a metric's runs."""
    centre = median(values)
    spread = math.sqrt(variance(values)) / mean(values) if len(values) > 1 and mean(values) else 0.0
    return {"runs": len(values), "median": centre, "min": min(values), "max": max(values), "cv": abs(spread)}


def compare(pairs):
    """`pairs` is [(name, better, ours, theirs)]; returns a verdict for each. The
    ratio is ours/theirs turned so that under 1 is always better for us."""
    verdicts = []
    for name, better, ours, theirs in pairs:
        usable = min(ours, default=0) > 0 and min(theirs, default=0) > 0
        if better == "higher":
            ours, theirs = theirs, ours
        verdict = {"name": name, "runs": [len(ours), len(theirs)]}
        verdicts.append(verdict)
        if usable:
            verdict["ratio"] = median(ours) / median(theirs)
        if min(len(ours), len(theirs)) < FEWEST_RUNS:
            verdict["verdict"] = "too few"
        elif not usable:
            verdict["verdict"] = "unclear"
        else:
            verdict["interval99"] = ratio_interval(ours, theirs, 0.99)
            verdict["interval95"] = ratio_interval(ours, theirs, 0.95)
            verdict["p"] = mann_whitney(ours, theirs)
    tested = [verdict for verdict in verdicts if "p" in verdict]
    for verdict, real in zip(tested, discoveries([verdict["p"] for verdict in tested])):
        (low, high), (low95, high95) = verdict["interval99"], verdict["interval95"]
        if real and high < 1 and verdict["ratio"] <= 1 - SMALLEST_DIFFERENCE:
            verdict["verdict"] = "faster"
        elif real and low > 1 and verdict["ratio"] >= 1 + SMALLEST_DIFFERENCE:
            verdict["verdict"] = "slower"
        elif low95 >= 1 / (1 + SAME_WITHIN) and high95 <= 1 + SAME_WITHIN:
            verdict["verdict"] = "same"
        else:
            verdict["verdict"] = "unclear"
    return verdicts
