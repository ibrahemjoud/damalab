#!/usr/bin/env python3
"""Independent high-precision H2 linear-gradient LSS reference.

Uses Python's Decimal at 60 digits and an independent adaptive Simpson
integration/bisection root solve for the fundamental gradient migration
equation with dwell time. It also evaluates the closed-form LSS solution.
The outputs are used as independent expected values in the Rust H2 tests.
"""

from decimal import Decimal, getcontext

getcontext().prec = 60

LN10 = Decimal(10).ln()


def k(phi, log10_kw, S):
    return (LN10 * (log10_kw - S * phi)).exp()


def phi_col(time_s, dwell_s, phi0, phi1, t_g):
    if time_s <= dwell_s:
        return phi0
    tau = time_s - dwell_s
    if tau >= t_g:
        return phi1
    return phi0 + (phi1 - phi0) * tau / t_g


def integrand(time_s, t0, dwell_s, phi0, phi1, t_g, log10_kw, S):
    phi = phi_col(time_s, dwell_s, phi0, phi1, t_g)
    return Decimal(1) / (t0 * k(phi, log10_kw, S))


def composite_simpson(f, a, b, panels):
    if b <= a:
        return Decimal(0)
    if panels % 2 == 1:
        panels += 1
    h = (b - a) / panels
    total = f(a) + f(b)
    for index in range(1, panels):
        weight = Decimal(4) if index % 2 == 1 else Decimal(2)
        total += weight * f(a + h * index)
    return total * h / 3


def integral(u, t0, dwell_s, phi0, phi1, t_g, log10_kw, S):
    if u <= 0:
        return Decimal(0)

    def f(t):
        return integrand(t, t0, dwell_s, phi0, phi1, t_g, log10_kw, S)

    points = [Decimal(0)]
    if Decimal(0) < dwell_s < u:
        points.append(dwell_s)
    if dwell_s + t_g < u and dwell_s + t_g > 0:
        points.append(dwell_s + t_g)
    points.append(u)
    points = sorted(set(points))
    total = Decimal(0)
    for left, right in zip(points, points[1:]):
        total += composite_simpson(f, left, right, 512)
    return total


def numeric_retention(t0, dwell_s, phi0, phi1, t_g, log10_kw, S):
    k0 = k(phi0, log10_kw, S)
    isocratic_u = t0 * k0
    if isocratic_u <= dwell_s:
        return t0 + isocratic_u
    target = Decimal(1)
    low = Decimal(0)
    high = isocratic_u
    while integral(high, t0, dwell_s, phi0, phi1, t_g, log10_kw, S) < target:
        high *= 2
    for _ in range(90):
        mid = (low + high) / 2
        if integral(mid, t0, dwell_s, phi0, phi1, t_g, log10_kw, S) < target:
            low = mid
        else:
            high = mid
    return t0 + (low + high) / 2


def closed_form(t0, dwell_s, phi0, phi1, t_g, log10_kw, S):
    k0 = k(phi0, log10_kw, S)
    isocratic_u = t0 * k0
    if isocratic_u <= dwell_s:
        return t0 + isocratic_u
    b = (phi1 - phi0) / t_g
    a = S * b * LN10
    migration = dwell_s + ((1 + a * (isocratic_u - dwell_s)).ln()) / a
    return t0 + migration


CASES = [
    {
        "name": "linear_with_dwell",
        "t0": Decimal("10"),
        "dwell": Decimal("15"),
        "phi0": Decimal("0.10"),
        "phi1": Decimal("0.90"),
        "t_g": Decimal("300"),
        "log10_kw": Decimal("3.0"),
        "S": Decimal("15.0"),
    },
    {
        "name": "linear_no_dwell",
        "t0": Decimal("10"),
        "dwell": Decimal("0"),
        "phi0": Decimal("0.10"),
        "phi1": Decimal("0.90"),
        "t_g": Decimal("300"),
        "log10_kw": Decimal("3.0"),
        "S": Decimal("15.0"),
    },
    {
        "name": "isocratic_before_dwell",
        "t0": Decimal("10"),
        "dwell": Decimal("100"),
        "phi0": Decimal("0.10"),
        "phi1": Decimal("0.90"),
        "t_g": Decimal("300"),
        "log10_kw": Decimal("2.0"),
        "S": Decimal("15.0"),
    },
    {
        "name": "linear_second_case",
        "t0": Decimal("8"),
        "dwell": Decimal("5"),
        "phi0": Decimal("0.20"),
        "phi1": Decimal("0.70"),
        "t_g": Decimal("240"),
        "log10_kw": Decimal("2.6"),
        "S": Decimal("12.0"),
    },
]


def main():
    for case in CASES:
        args = (
            case["t0"],
            case["dwell"],
            case["phi0"],
            case["phi1"],
            case["t_g"],
            case["log10_kw"],
            case["S"],
        )
        numeric = numeric_retention(*args)
        closed = closed_form(*args)
        print(
            f"{case['name']}: numeric={numeric:.15f} closed={closed:.15f} "
            f"diff={abs(numeric - closed):.3e}"
        )


if __name__ == "__main__":
    main()
