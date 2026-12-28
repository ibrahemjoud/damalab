# DamaLab: Build Specification

For the coding agent (DeepSeek V4.1 Flash 1214) · Owner: Ibrahim · 28 December 2026

## Your task

Build **DamaLab**, an open-source, offline chemistry lab simulator in Rust for web, Windows (exe) and Android (apk). Outcomes must be **calculated** from species properties, not looked up as stored reaction equations. This document is complete on its own. Work through one milestone at a time and stop after each for the owner’s review.

## Fixed decisions

| Item | Decision |
| --- | --- |
| Language and interface | Rust, egui + wgpu (eframe) |
| Licence | GPL-3.0-or-later |
| Version one | Water chemistry, plus radioactive decay |
| Data | Open sources only |
| Testing | All four methods below |
| Graphics | Clean 2D with modest effects, 3D menu entry marked coming later |
| Network | None required at run time |

## Rules you must follow

1. **Never invent scientific data.** Every value needs a source, version, licence, units, valid temperature range and uncertainty (or “not stated”).
2. **Never invent reference results.** A test’s expected value must come from an analytic formula, a named publication or an actual run of a reference tool. If you cannot obtain it, mark the test `ignored` and tell the owner.
3. Do not weaken a tolerance or delete a test to make it pass.
4. When data is missing, return **Unknown**. Do not guess.
5. No hardcoded reaction outcomes in the core.
6. Check the latest stable crate versions and licences before adding them, pin them, and commit `Cargo.lock`. All must be GPL-3.0 compatible.
7. `sim-core` has no graphics, file or network dependencies and builds for native and WebAssembly.
8. No `unwrap` on user or data input. Report solver failure clearly.

## Scope of version one

- Aqueous solutions, 0–100 °C, about 1 bar, dilute to moderate concentration.
- Acids and bases, buffers, salt dissolution, precipitation, redox, gas release, heat of reaction.
- Starting elements: H, C, N, O, Na, Mg, Al, P, S, Cl, K, Ca, Mn, Fe, Cu, Zn, Br, Ag, I, Ba, Pb.
- Radioactive decay chains, activity and decay heat.
- The data model must accept every element and later organic species without redesign.

**Excluded:** explosive performance, synthesis routes for hazardous agents, fission chains and criticality.

## Workspace

| Crate | Contents |
| --- | --- |
| `sim-core` | State, units, solvers |
| `sim-data` | Data loading, validation, provenance |
| `sim-addons` | Data packs, later Rhai scripts |
| `sim-view` | 2D bench and graphs |
| `sim-app` | Menus and platform builds |
| `sim-cli` | Headless scenarios and tests |

## Science requirements

### State

Element and charge totals, amounts of each species per phase, temperature, pressure, volume, mass of water and time. Use SI internally with typed units.

### Equilibrium

Minimise total Gibbs energy G = Σ nᵢμᵢ, where μᵢ = μ°ᵢ + RT ln aᵢ, subject to element and charge balance and nᵢ ≥ 0. Phases can appear and disappear. Use scaled or logarithmic variables for trace species.

### Activity

Start with the Davies equation: log₁₀ γ = −A z² (√I / (1 + √I) − 0.3 I), with A about 0.509 at 25 °C and temperature dependent. Warn above an ionic strength of 0.5 mol/kg. Keep the model behind a trait so Pitzer can be added.

### Time and heat

Equilibrium alone has no time. Add rate laws with Arrhenius parameters, solved with a stiff integrator, only where sourced rates exist. Otherwise show the equilibrium state and label timing Unknown. Some equilibria are kinetically blocked (for example dissolved N₂ does not turn into nitrate), so data must be able to mark slow redox couples as disabled, with a visible note. Heat follows from enthalpy changes and heat capacity, with optional loss to the room.

### Decay

Solve the Bateman equations in a numerically stable way, including branching and nearly equal half-lives. Time spans from microseconds to billions of years.

## Accuracy labels

| Label | Meaning |
| --- | --- |
| Measured | Experimental value used directly |
| Calculated | Model applied to sourced data within its valid range |
| Estimated | Predicted data, or model outside its range |
| Scripted | From an add-on rule |
| Unknown | Not enough data |

Every displayed number carries a label, method and sources. A derived result takes the weakest label among its inputs. Clicking a value shows why it has that label.

## Data

Candidate sources: USGS PHREEQC databases, NASA CEA thermodynamic data, CODATA, PubChem, IAEA and ENSDF nuclear data, Crystallography Open Database. **Audit first:** confirm from each source’s own terms that it may be redistributed in a GPL project, and record this in `DATA_LICENSES.md`. Exclude anything unclear and report it. Do not bundle NIST WebBook data unless its terms clearly allow it.

Store data as versioned TOML or JSON with a schema. A validator rejects missing provenance, bad units and unbalanced formulas. Reference state: 298.15 K and 1 bar.

## Testing

- **A. Reference solvers:** compare with PHREEQC (aqueous) and Cantera (gas checks) using matching data. They are test tools, not app dependencies.
- **B. Published experiments:** a sourced benchmark set of pH, solubility, reaction heat and half-lives.
- **C. Blind tests:** the owner keeps a separate set you do not see. Provide a CLI command that runs any scenario file and prints a report.
- **D. Expert review:** produce a document of models, assumptions, ranges and known gaps for a chemist. The review itself is done by a person.

Always add property tests for mass, charge and energy balance.

| Check | Expected | Tolerance |
| --- | --- | --- |
| Decay after one half-life | 50% of parent left | 0.1% |
| Pure water at 25 °C | pH 7.00 | 0.02 |
| 0.001 mol/kg HCl | pH about 3.02 | 0.05 |
| 0.1 mol/kg acetic acid | pH about 2.88 | 0.05 |
| Mix AgNO₃ and NaCl solutions | AgCl precipitates, matches PHREEQC | 2% on amount |

## Interface

- **Bench:** beaker or flask, add reagents by amount or concentration, heater, stirrer, thermometer, pH probe.
- **Effects:** colour, precipitate, bubbles and glow, driven by computed values. Colours come from data and are marked illustrative.
- **Panels:** graphs over time, species table, accuracy inspector.
- **Menu:** Lab, Periodic table and isotopes, Data browser, Experiments, Add-ons, Settings, 3D view (coming later).
- Works with mouse and touch. The solver never blocks the interface.

## Add-ons

A folder with a manifest (name, version, licence, sources) and data files. Rhai scripts come after data packs work: sandboxed, no file or network access, operation limits, results labelled Scripted and checked for mass and charge balance.

## Milestones

| # | Deliverable | Done when |
| --- | --- | --- |
| M0 | Workspace, CI, licence, empty app on web, Windows and Android | All three builds launch |
| M1 | Data licence audit, schema, validator, units | Owner approves the source list |
| M2 | Decay engine and CLI | Decay tests pass, including a multi-step chain |
| M3 | Equilibrium: acids, bases, activity | First four table checks pass |
| M4 | Precipitation, gases, redox, heat | PHREEQC comparisons pass |
| M5 | Time and sourced kinetics | Analytic first and second order cases pass |
| M6 | 2D bench and inspector | A full experiment runs on all platforms |
| M7 | Data packs, then scripting | A sample pack loads without recompiling |
| M8 | Benchmarks, docs, release | Test report and expert review document ready |

## How to report

At the end of each milestone give: what was built, exact commands to build and test, real test output, data added with sources, known limits and open questions. Say plainly if something was not run or does not work.

## Start here

Read this whole document. List anything unclear or that you believe is wrong. Then propose the file layout and crate list for M0 and wait for approval.
