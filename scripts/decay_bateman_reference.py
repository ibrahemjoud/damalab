#!/usr/bin/env python3
"""Independent arbitrary-precision Bateman reference values for M2 decay tests.

Uses only Python's standard-library decimal module (no DamaLab code).
The formulas are the closed-form two-step Bateman solutions for A -> B -> C
(and branching A -> 0.6 B -> C plus 0.4 unmodelled sink).  Values are printed
with 30 significant digits; tests use tolerances far wider than the decimal
rounding and f64 input rounding (~1e-16).
"""

from decimal import Decimal, getcontext

getcontext().prec = 120
getcontext().Emax = 999999999
getcontext().Emin = -999999999

LN2 = Decimal(2).ln()
YEAR = Decimal("365.25") * Decimal("86400")
PARENT_HALF_LIFE = Decimal("4.5e9") * YEAR
N0 = Decimal("1e6")


def exp_neg(value: Decimal) -> Decimal:
    # exp(-x) underflows to zero for x > 1000 at any relevant precision.
    if value > Decimal(1000):
        return Decimal(0)
    return (-value).exp()


def two_step(half_a: Decimal, half_b: Decimal, t: Decimal):
    la = LN2 / half_a
    lb = LN2 / half_b
    ea = exp_neg(la * t)
    eb = exp_neg(lb * t)
    na = N0 * ea
    nb = N0 * la / (lb - la) * (ea - eb)
    nc = N0 - na - nb
    return na, nb, nc


def show(name: str, values: dict[str, Decimal]) -> None:
    print(f"[{name}]")
    for key, value in values.items():
        print(f"  {key} = {value:.30E}")
    print()


def main() -> None:
    # Moderate two-step chain: A(10 s) -> B(3 s) -> C(stable), t = 5 s.
    na, nb, nc = two_step(Decimal(10), Decimal(3), Decimal(5))
    show("moderate_two_step", {"A": na, "B": nb, "C": nc})

    # Stiff chains: 4.5-billion-Julian-year parent -> very short-lived daughter -> stable.
    for label, half_b in [("stiff_1e-12", Decimal("1e-12")), ("stiff_1e-22", Decimal("1e-22"))]:
        na, nb, nc = two_step(PARENT_HALF_LIFE, half_b, PARENT_HALF_LIFE)
        show(label, {"A": na, "B": nb, "C": nc})

    # Stiff branching: A -> 0.6 B(fast) -> C(stable), A -> 0.4 unmodelled sink.
    la = LN2 / PARENT_HALF_LIFE
    lb = LN2 / Decimal("1e-22")
    t = PARENT_HALF_LIFE
    ea = exp_neg(la * t)
    eb = exp_neg(lb * t)
    na = N0 * ea
    nb = Decimal("0.6") * N0 * la / (lb - la) * (ea - eb)
    nc = Decimal("0.6") * N0 * (Decimal(1) - ea) - nb
    sink = Decimal("0.4") * N0 * (Decimal(1) - ea)
    show("stiff_branching_sink", {"A": na, "B": nb, "C": nc, "sink": sink})


if __name__ == "__main__":
    main()
