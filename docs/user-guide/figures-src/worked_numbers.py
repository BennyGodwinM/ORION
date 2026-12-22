"""Worked numbers quoted in chapters 11, 12, 13 and 14 of the User Guide.

Each function repeats, in plain Python, the formula the application uses (the crate that
implements it is named in the docstring), so a reader can reproduce every number in the book.
Run:  python3 worked_numbers.py
"""
import math

C_MU = 0.09


def inflow_turbulence(u, intensity_percent, length):
    """case-writer dict_writer::inflow_turbulence."""
    i = intensity_percent / 100.0
    k = 1.5 * (u * i) ** 2
    eps = C_MU ** 0.75 * k ** 1.5 / length
    omega = math.sqrt(k) / (C_MU ** 0.25 * length)
    return k, eps, omega


def first_layer(u, length, rho, nu, y_plus):
    """meshing yplus::first_layer_thickness_m."""
    re = u * length / nu
    cf = 0.026 * re ** (-1.0 / 7.0)
    tau = cf * 0.5 * rho * u ** 2
    u_tau = math.sqrt(tau / rho)
    return re, cf, tau, u_tau, y_plus * nu / u_tau


def layer_stack(first, n, expansion):
    """Thickness of each layer and total, for a first layer and a growth ratio."""
    t = [first * expansion ** i for i in range(n)]
    return t, sum(t)


def cells_at_level(base, level):
    return base / 2 ** level


if __name__ == "__main__":
    print("== inflow turbulence ==")
    for u, i, l in [(10.0, 5.0, 0.07), (50.0, 1.0, 0.07), (30.0, 0.5, 0.01)]:
        k, e, w = inflow_turbulence(u, i, l)
        print(f"U={u} I={i}% L={l}: k={k:.6g} eps={e:.6g} omega={w:.6g}  (U*I={u*i/100:.4g})")

    print("\n== first layer thickness (rho=1.225, nu=1.5e-5) ==")
    for u, l, yp in [(50, 1.0, 1), (50, 1.0, 30), (50, 1.0, 100), (10, 0.5, 1), (10, 0.5, 30), (30, 0.2, 1)]:
        re, cf, tau, ut, y1 = first_layer(u, l, 1.225, 1.5e-5, yp)
        print(f"U={u} L={l} y+={yp}: Re={re:.4g} Cf={cf:.5g} tau_w={tau:.5g} u_tau={ut:.5g} y1={y1:.4g} m")

    print("\n== layer stack: y1=7.69e-6, 1.2 growth ==")
    for n in (10, 15, 20, 25):
        t, tot = layer_stack(7.69e-6, n, 1.2)
        print(n, f"last={t[-1]:.4g} total={tot:.4g}")

    print("\n== refinement levels, base 0.5 m ==")
    for lv in range(0, 9):
        print(lv, f"{cells_at_level(500.0, lv):.4g} mm")

    print("\n== wing-box defaults (mm) ==")
    base = 1000 / 2
    target = 100 / 10
    lvl = 0
    while base / 2 ** lvl > target:
        lvl += 1
    print("base", base, "target", target, "level", lvl, "cell", base / 2 ** lvl)

    print("\n== forces ==")
    rho, u, a, lref = 1.225, 30.0, 0.2, 1.0
    q = 0.5 * rho * u ** 2
    print("q=", q, "N/m2; Cd for F=25 N ->", 25 / (q * a))
    print("moment M=-1.8 N m -> Cm", -1.8 / (q * a * lref))
