//! Pitzer specific-ion-interaction activity model.
//!
//! Implements the standard Pitzer equations for ions and neutral species
//! using source-supplied interaction parameters. Multi-coefficient source
//! records use the approved PHREEQC temperature form
//! `P(T) = A0 + A1(1/T - 1/Tr) + A2 ln(T/Tr) + A3(T - Tr) + A4(T^2 - Tr^2) + A5(1/T^2 - 1/Tr^2)`
//! with `Tr = 298.15 K`; single-value records are valid
//! at 298.15 K only and a wider declared range is rejected. `A_phi(T)` is
//! derived from IAPWS water properties via the Debye-Huckel `A(T)` relation
//! `A_phi = A ln(10)/3`. The unsymmetric-mixing (`Etheta`) correction is not
//! included; this limitation is recorded in the model note.

use std::collections::BTreeMap;

use crate::accuracy::AccuracyLabel;
use crate::equilibrium::{ActivityError, ActivityEvaluation, ActivityModel, ActivitySpeciesInput};
use crate::water;

/// One source Pitzer parameter record with its temperature coefficients.
#[derive(Debug, Clone, PartialEq)]
pub struct PitzerInteraction {
    /// Parameter kind (`b0`, `b1`, `b2`, `c0`, `theta`, `lambda`, `psi`, `zeta`).
    pub kind: String,
    /// Species names in source order.
    pub components: Vec<String>,
    /// One to six PHREEQC temperature coefficients (`A0..A5`). One coefficient
    /// is a 298.15 K-only value; two or more use the approved PHREEQC
    /// temperature expression.
    pub coefficients: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq)]
struct PitzerCoefficients {
    values: Vec<f64>,
}

impl PitzerCoefficients {
    fn new(values: &[f64]) -> Result<Self, ActivityError> {
        if values.is_empty() || values.len() > 6 || values.iter().any(|v| !v.is_finite()) {
            return Err(ActivityError::InvalidParameter(
                "Pitzer parameter requires one to six finite temperature coefficients".to_owned(),
            ));
        }
        Ok(Self {
            values: values.to_vec(),
        })
    }

    fn is_298_15_only(&self) -> bool {
        self.values.len() == 1
    }

    fn evaluate(&self, temperature_k: f64) -> f64 {
        let a0 = self.values[0];
        if self.values.len() == 1 || (temperature_k - 298.15).abs() < 1.0e-9 {
            return a0;
        }
        let tr = 298.15_f64;
        let get = |index: usize| self.values.get(index).copied().unwrap_or(0.0);
        a0 + get(1) * (1.0 / temperature_k - 1.0 / tr)
            + get(2) * (temperature_k / tr).ln()
            + get(3) * (temperature_k - tr)
            + get(4) * (temperature_k * temperature_k - tr * tr)
            + get(5) * (1.0 / (temperature_k * temperature_k) - 1.0 / (tr * tr))
    }
}

fn eval_option(value: Option<&PitzerCoefficients>, temperature_k: f64) -> f64 {
    value.map_or(0.0, |coefficients| coefficients.evaluate(temperature_k))
}

fn resolved_pair(
    map: &BTreeMap<(String, String), PitzerCoefficients>,
    key: (String, String),
    temperature_k: f64,
) -> f64 {
    map.get(&key)
        .map_or(0.0, |coefficients| coefficients.evaluate(temperature_k))
}

fn resolved_triple(
    map: &BTreeMap<(String, String, String), PitzerCoefficients>,
    key: (String, String, String),
    temperature_k: f64,
) -> f64 {
    map.get(&key)
        .map_or(0.0, |coefficients| coefficients.evaluate(temperature_k))
}

fn temperature_in_range(temperature_k: f64, min_k: f64, max_k: f64) -> bool {
    temperature_k.is_finite() && temperature_k >= min_k - 1.0e-9 && temperature_k <= max_k + 1.0e-9
}

#[derive(Debug, Clone, Default)]
struct Binary {
    b0: Option<PitzerCoefficients>,
    b1: Option<PitzerCoefficients>,
    b2: Option<PitzerCoefficients>,
    cphi: Option<PitzerCoefficients>,
}

fn pair_key(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_owned(), b.to_owned())
    } else {
        (b.to_owned(), a.to_owned())
    }
}

fn triple_key(a: &str, b: &str, c: &str) -> (String, String, String) {
    let mut items = [a.to_owned(), b.to_owned(), c.to_owned()];
    items.sort();
    let [x, y, z] = items;
    (x, y, z)
}

/// A Pitzer activity model with validated source parameters.
#[derive(Debug, Clone)]
pub struct PitzerActivity {
    b: f64,
    binary: BTreeMap<(String, String), Binary>,
    theta: BTreeMap<(String, String), PitzerCoefficients>,
    lambda: BTreeMap<(String, String), PitzerCoefficients>,
    psi: BTreeMap<(String, String, String), PitzerCoefficients>,
    zeta: BTreeMap<(String, String, String), PitzerCoefficients>,
    ionic_strength_warning_mol_per_kg: Option<f64>,
    accuracy: AccuracyLabel,
    temperature_range: (f64, f64),
}

impl PitzerActivity {
    /// Construct a Pitzer model using IAPWS-derived `A_phi(T)` and source
    /// interaction records.
    pub fn new(
        b: f64,
        interactions: &[PitzerInteraction],
        species_charges: &BTreeMap<String, i32>,
        ionic_strength_warning_mol_per_kg: Option<f64>,
        accuracy: AccuracyLabel,
        temperature_range: (f64, f64),
    ) -> Result<Self, ActivityError> {
        if !b.is_finite() || b <= 0.0 {
            return Err(ActivityError::InvalidParameter(
                "Pitzer b must be finite and positive".to_owned(),
            ));
        }
        let (min_k, max_k) = temperature_range;
        if !min_k.is_finite() || !max_k.is_finite() || min_k <= 0.0 || max_k < min_k {
            return Err(ActivityError::InvalidParameter(
                "invalid Pitzer temperature range".to_owned(),
            ));
        }
        if min_k < water::IAPWS_LIQUID_T_MIN_K - 1.0e-9
            || max_k > water::IAPWS_LIQUID_T_MAX_K + 1.0e-9
        {
            return Err(ActivityError::InvalidParameter(format!(
                "Pitzer temperature range [{min_k}, {max_k}] K is outside the IAPWS water-property range [{}, {}] K",
                water::IAPWS_LIQUID_T_MIN_K,
                water::IAPWS_LIQUID_T_MAX_K
            )));
        }
        if 298.15 < min_k - 1.0e-9 || 298.15 > max_k + 1.0e-9 {
            return Err(ActivityError::InvalidParameter(format!(
                "Pitzer temperature range [{min_k}, {max_k}] K must contain the 298.15 K reference"
            )));
        }
        let mut has_single_value_parameter = false;
        let mut binary: BTreeMap<(String, String), Binary> = BTreeMap::new();
        let mut theta = BTreeMap::new();
        let mut lambda = BTreeMap::new();
        let mut psi = BTreeMap::new();
        let mut zeta = BTreeMap::new();
        for interaction in interactions {
            let coefficients = PitzerCoefficients::new(&interaction.coefficients)?;
            if coefficients.is_298_15_only() {
                has_single_value_parameter = true;
            }
            if !species_charges.is_empty() {
                for component in &interaction.components {
                    if !species_charges.contains_key(component) {
                        return Err(ActivityError::InvalidParameter(format!(
                            "Pitzer parameter references unknown species `{component}`"
                        )));
                    }
                }
            }
            let kind = interaction.kind.to_ascii_lowercase();
            match kind.as_str() {
                "b0" | "b1" | "b2" | "c0" => {
                    let [left, right] = match interaction.components.as_slice() {
                        [a, bcomp] => [a.as_str(), bcomp.as_str()],
                        _ => {
                            return Err(ActivityError::InvalidParameter(format!(
                                "Pitzer {kind} requires two components"
                            )));
                        }
                    };
                    let entry = binary.entry(pair_key(left, right)).or_default();
                    match kind.as_str() {
                        "b0" => entry.b0 = Some(coefficients),
                        "b1" => entry.b1 = Some(coefficients),
                        "b2" => entry.b2 = Some(coefficients),
                        "c0" => entry.cphi = Some(coefficients),
                        _ => {}
                    }
                }
                "theta" => {
                    let [left, right] = match interaction.components.as_slice() {
                        [a, bcomp] => [a.as_str(), bcomp.as_str()],
                        _ => {
                            return Err(ActivityError::InvalidParameter(
                                "Pitzer theta requires two components".to_owned(),
                            ));
                        }
                    };
                    theta.insert(pair_key(left, right), coefficients);
                }
                "lambda" => {
                    let [left, right] = match interaction.components.as_slice() {
                        [a, bcomp] => [a.as_str(), bcomp.as_str()],
                        _ => {
                            return Err(ActivityError::InvalidParameter(
                                "Pitzer lambda requires two components".to_owned(),
                            ));
                        }
                    };
                    lambda.insert(pair_key(left, right), coefficients);
                }
                "psi" => {
                    let [a, bcomp, c] = match interaction.components.as_slice() {
                        [a, bcomp, c] => [a.as_str(), bcomp.as_str(), c.as_str()],
                        _ => {
                            return Err(ActivityError::InvalidParameter(
                                "Pitzer psi requires three components".to_owned(),
                            ));
                        }
                    };
                    psi.insert(triple_key(a, bcomp, c), coefficients);
                }
                "zeta" => {
                    let [a, bcomp, c] = match interaction.components.as_slice() {
                        [a, bcomp, c] => [a.as_str(), bcomp.as_str(), c.as_str()],
                        _ => {
                            return Err(ActivityError::InvalidParameter(
                                "Pitzer zeta requires three components".to_owned(),
                            ));
                        }
                    };
                    zeta.insert(triple_key(a, bcomp, c), coefficients);
                }
                other => {
                    return Err(ActivityError::InvalidParameter(format!(
                        "unsupported Pitzer parameter kind `{other}`"
                    )));
                }
            }
        }
        if has_single_value_parameter
            && ((min_k - 298.15).abs() > 1.0e-9 || (max_k - 298.15).abs() > 1.0e-9)
        {
            return Err(ActivityError::InvalidParameter(
                "single-value Pitzer parameters are valid at 298.15 K only; the model temperature range must be [298.15, 298.15] K".to_owned(),
            ));
        }
        Ok(Self {
            b,
            binary,
            theta,
            lambda,
            psi,
            zeta,
            ionic_strength_warning_mol_per_kg,
            accuracy,
            temperature_range,
        })
    }

    /// IAPWS-derived Pitzer `A_phi(T)` parameter at the given temperature.
    pub fn a_phi_at(&self, temperature_k: f64) -> Result<f64, ActivityError> {
        let (min_k, max_k) = self.temperature_range;
        if !temperature_in_range(temperature_k, min_k, max_k) {
            return Err(ActivityError::UnsupportedTemperature {
                temperature_k,
                min_k,
                max_k,
            });
        }
        water::pitzer_a_phi(temperature_k)
            .map_err(|error| ActivityError::InvalidParameter(error.to_string()))
    }

    fn binary_terms(
        &self,
        temperature_k: f64,
        cation: &str,
        anion: &str,
        zc: i32,
        za: i32,
        ionic_strength: f64,
    ) -> (f64, f64, f64) {
        let key = pair_key(cation, anion);
        let params = self.binary.get(&key);
        let b0 = params.map_or(0.0, |p| eval_option(p.b0.as_ref(), temperature_k));
        let b1 = params.map_or(0.0, |p| eval_option(p.b1.as_ref(), temperature_k));
        let b2 = params.map_or(0.0, |p| eval_option(p.b2.as_ref(), temperature_k));
        let cphi = params.map_or(0.0, |p| eval_option(p.cphi.as_ref(), temperature_k));
        let (alpha1, alpha2) = if zc.abs() == 2 && za.abs() == 2 {
            (1.4, 12.0)
        } else {
            (2.0, 0.0)
        };
        let sqrt_i = ionic_strength.sqrt();
        let x1 = alpha1 * sqrt_i;
        let x2 = alpha2 * sqrt_i;
        let g = |x: f64| -> f64 {
            if x.abs() < 1.0e-12 {
                1.0
            } else {
                2.0 * (1.0 - (1.0 + x) * (-x).exp()) / (x * x)
            }
        };
        let gp = |x: f64| -> f64 {
            if x.abs() < 1.0e-8 {
                -1.0 / 3.0 + x / 4.0
            } else {
                2.0 * ((x * x + 2.0 + 2.0 * x) * (-x).exp() - 2.0) / (x * x * x)
            }
        };
        let b_value = b0 + b1 * g(x1) + if alpha2 > 0.0 { b2 * g(x2) } else { 0.0 };
        let b_prime = if sqrt_i < 1.0e-12 {
            0.0
        } else {
            (b1 * gp(x1) * alpha1
                + if alpha2 > 0.0 {
                    b2 * gp(x2) * alpha2
                } else {
                    0.0
                })
                / (2.0 * sqrt_i)
        };
        let c_value = if zc == 0 || za == 0 {
            0.0
        } else {
            cphi / (2.0 * (f64::from(zc.abs()) * f64::from(za.abs())).sqrt())
        };
        (b_value, b_prime, c_value)
    }

    /// Compute ln gamma values and excess Gibbs function for one composition.
    fn compute(
        &self,
        temperature_k: f64,
        a_phi: f64,
        species: &[ActivitySpeciesInput<'_>],
        molalities: &[f64],
    ) -> (Vec<f64>, f64, f64) {
        let count = species.len();
        let mut ionic_strength = 0.0;
        let mut z_sum = 0.0;
        for (input, molality) in species.iter().zip(molalities.iter()) {
            let z = f64::from(input.charge);
            ionic_strength += 0.5 * *molality * z * z;
            z_sum += *molality * z.abs();
        }
        if ionic_strength == 0.0 {
            return (vec![0.0; count], 0.0, 0.0);
        }
        let sqrt_i = ionic_strength.sqrt();
        let b = self.b;
        let b_sqrt = b * sqrt_i;
        let f_gamma = -a_phi * (sqrt_i / (1.0 + b_sqrt) + (2.0 / b) * (1.0 + b_sqrt).ln());
        let cations: Vec<usize> = species
            .iter()
            .enumerate()
            .filter(|(_, input)| input.charge > 0)
            .map(|(index, _)| index)
            .collect();
        let anions: Vec<usize> = species
            .iter()
            .enumerate()
            .filter(|(_, input)| input.charge < 0)
            .map(|(index, _)| index)
            .collect();
        let neutrals: Vec<usize> = species
            .iter()
            .enumerate()
            .filter(|(_, input)| input.charge == 0)
            .map(|(index, _)| index)
            .collect();

        let mut pair_cache: BTreeMap<(usize, usize), (f64, f64, f64)> = BTreeMap::new();
        let mut f_value = f_gamma;
        for &ci in &cations {
            for &ai in &anions {
                let (bv, bp, cv) = self.binary_terms(
                    temperature_k,
                    species[ci].id,
                    species[ai].id,
                    species[ci].charge,
                    species[ai].charge,
                    ionic_strength,
                );
                pair_cache.insert((ci, ai), (bv, bp, cv));
                f_value += molalities[ci] * molalities[ai] * bp;
            }
        }

        let mut ln_gammas = vec![0.0; count];
        let mut g_excess = -(4.0 * ionic_strength * a_phi / b) * (1.0 + b_sqrt).ln();
        for &ci in &cations {
            for &ai in &anions {
                if let Some(&(bv, _, cv)) = pair_cache.get(&(ci, ai)) {
                    let mc = molalities[ci];
                    let ma = molalities[ai];
                    g_excess += 2.0 * mc * ma * bv + mc * ma * z_sum * cv;
                }
            }
        }
        for i in 0..cations.len() {
            for j in (i + 1)..cations.len() {
                let ci = cations[i];
                let cj = cations[j];
                let value = resolved_pair(
                    &self.theta,
                    pair_key(species[ci].id, species[cj].id),
                    temperature_k,
                );
                if value != 0.0 {
                    g_excess += molalities[ci] * molalities[cj] * 2.0 * value;
                }
            }
        }
        for i in 0..anions.len() {
            for j in (i + 1)..anions.len() {
                let ai = anions[i];
                let aj = anions[j];
                let value = resolved_pair(
                    &self.theta,
                    pair_key(species[ai].id, species[aj].id),
                    temperature_k,
                );
                if value != 0.0 {
                    g_excess += molalities[ai] * molalities[aj] * 2.0 * value;
                }
            }
        }
        for &ni in &neutrals {
            for &ci in &cations {
                let lambda = resolved_pair(
                    &self.lambda,
                    pair_key(species[ni].id, species[ci].id),
                    temperature_k,
                );
                if lambda != 0.0 {
                    g_excess += 2.0 * molalities[ni] * molalities[ci] * lambda;
                }
            }
            for &ai in &anions {
                let lambda = resolved_pair(
                    &self.lambda,
                    pair_key(species[ni].id, species[ai].id),
                    temperature_k,
                );
                if lambda != 0.0 {
                    g_excess += 2.0 * molalities[ni] * molalities[ai] * lambda;
                }
            }
            for i in 0..neutrals.len() {
                for j in (i + 1)..neutrals.len() {
                    let ni2 = neutrals[i];
                    let nj2 = neutrals[j];
                    let lambda = resolved_pair(
                        &self.lambda,
                        pair_key(species[ni2].id, species[nj2].id),
                        temperature_k,
                    );
                    if lambda != 0.0 {
                        g_excess += 2.0 * molalities[ni2] * molalities[nj2] * lambda;
                    }
                }
            }
            let self_lambda = resolved_pair(
                &self.lambda,
                pair_key(species[ni].id, species[ni].id),
                temperature_k,
            );
            if self_lambda != 0.0 {
                g_excess += molalities[ni] * molalities[ni] * self_lambda;
            }
        }
        // Psi triple interactions in g_excess.
        for i in 0..cations.len() {
            for j in (i + 1)..cations.len() {
                let ci = cations[i];
                let cj = cations[j];
                for &ai in &anions {
                    let value = resolved_triple(
                        &self.psi,
                        triple_key(species[ci].id, species[cj].id, species[ai].id),
                        temperature_k,
                    );
                    if value != 0.0 {
                        g_excess += molalities[ci] * molalities[cj] * molalities[ai] * value;
                    }
                }
            }
        }
        for i in 0..anions.len() {
            for j in (i + 1)..anions.len() {
                let ai = anions[i];
                let aj = anions[j];
                for &ci in &cations {
                    let value = resolved_triple(
                        &self.psi,
                        triple_key(species[ai].id, species[aj].id, species[ci].id),
                        temperature_k,
                    );
                    if value != 0.0 {
                        g_excess += molalities[ai] * molalities[aj] * molalities[ci] * value;
                    }
                }
            }
        }
        for &ni in &neutrals {
            for &ci in &cations {
                for &ai in &anions {
                    let value = resolved_triple(
                        &self.zeta,
                        triple_key(species[ni].id, species[ci].id, species[ai].id),
                        temperature_k,
                    );
                    if value != 0.0 {
                        g_excess += 2.0 * molalities[ni] * molalities[ci] * molalities[ai] * value;
                    }
                }
            }
        }

        // Cation gammas.
        for &ci in &cations {
            let z = f64::from(species[ci].charge);
            let mut value = z * z * f_value;
            for &ai in &anions {
                if let Some(&(bv, _, cv)) = pair_cache.get(&(ci, ai)) {
                    value += molalities[ai] * (2.0 * bv + z_sum * cv);
                }
            }
            for &cj in &cations {
                if cj == ci {
                    continue;
                }
                let phi = resolved_pair(
                    &self.theta,
                    pair_key(species[ci].id, species[cj].id),
                    temperature_k,
                );
                let mut psi_sum = 0.0;
                for &ai in &anions {
                    psi_sum += molalities[ai]
                        * resolved_triple(
                            &self.psi,
                            triple_key(species[ci].id, species[cj].id, species[ai].id),
                            temperature_k,
                        );
                }
                value += molalities[cj] * (2.0 * phi + psi_sum);
            }
            for i in 0..anions.len() {
                for j in (i + 1)..anions.len() {
                    let ai = anions[i];
                    let aj = anions[j];
                    let psi = resolved_triple(
                        &self.psi,
                        triple_key(species[ci].id, species[ai].id, species[aj].id),
                        temperature_k,
                    );
                    value += molalities[ai] * molalities[aj] * psi;
                }
            }
            let mut c_sum = 0.0;
            for &cj in &cations {
                for &ai in &anions {
                    if let Some(&(_, _, cv)) = pair_cache.get(&(cj, ai)) {
                        c_sum += molalities[cj] * molalities[ai] * cv;
                    }
                }
            }
            value += z.abs() * c_sum;
            for &ni in &neutrals {
                value += 2.0
                    * molalities[ni]
                    * resolved_pair(
                        &self.lambda,
                        pair_key(species[ni].id, species[ci].id),
                        temperature_k,
                    );
                for &ai in &anions {
                    value += molalities[ni]
                        * molalities[ai]
                        * resolved_triple(
                            &self.zeta,
                            triple_key(species[ni].id, species[ci].id, species[ai].id),
                            temperature_k,
                        );
                }
            }
            ln_gammas[ci] = value;
        }
        // Anion gammas.
        for &ai in &anions {
            let z = f64::from(species[ai].charge);
            let mut value = z * z * f_value;
            for &ci in &cations {
                if let Some(&(bv, _, cv)) = pair_cache.get(&(ci, ai)) {
                    value += molalities[ci] * (2.0 * bv + z_sum * cv);
                }
            }
            for &aj in &anions {
                if aj == ai {
                    continue;
                }
                let phi = resolved_pair(
                    &self.theta,
                    pair_key(species[ai].id, species[aj].id),
                    temperature_k,
                );
                let mut psi_sum = 0.0;
                for &ci in &cations {
                    psi_sum += molalities[ci]
                        * resolved_triple(
                            &self.psi,
                            triple_key(species[ai].id, species[aj].id, species[ci].id),
                            temperature_k,
                        );
                }
                value += molalities[aj] * (2.0 * phi + psi_sum);
            }
            for i in 0..cations.len() {
                for j in (i + 1)..cations.len() {
                    let ci = cations[i];
                    let cj = cations[j];
                    let psi = resolved_triple(
                        &self.psi,
                        triple_key(species[ci].id, species[cj].id, species[ai].id),
                        temperature_k,
                    );
                    value += molalities[ci] * molalities[cj] * psi;
                }
            }
            let mut c_sum = 0.0;
            for &ci in &cations {
                for &aj in &anions {
                    if let Some(&(_, _, cv)) = pair_cache.get(&(ci, aj)) {
                        c_sum += molalities[ci] * molalities[aj] * cv;
                    }
                }
            }
            value += z.abs() * c_sum;
            for &ni in &neutrals {
                value += 2.0
                    * molalities[ni]
                    * resolved_pair(
                        &self.lambda,
                        pair_key(species[ni].id, species[ai].id),
                        temperature_k,
                    );
                for &ci in &cations {
                    value += molalities[ni]
                        * molalities[ci]
                        * resolved_triple(
                            &self.zeta,
                            triple_key(species[ni].id, species[ci].id, species[ai].id),
                            temperature_k,
                        );
                }
            }
            ln_gammas[ai] = value;
        }
        // Neutral gammas.
        for &ni in &neutrals {
            let mut value = 0.0;
            for &ci in &cations {
                value += 2.0
                    * molalities[ci]
                    * resolved_pair(
                        &self.lambda,
                        pair_key(species[ni].id, species[ci].id),
                        temperature_k,
                    );
                for &ai in &anions {
                    value += molalities[ci]
                        * molalities[ai]
                        * resolved_triple(
                            &self.zeta,
                            triple_key(species[ni].id, species[ci].id, species[ai].id),
                            temperature_k,
                        );
                }
            }
            for &ai in &anions {
                value += 2.0
                    * molalities[ai]
                    * resolved_pair(
                        &self.lambda,
                        pair_key(species[ni].id, species[ai].id),
                        temperature_k,
                    );
            }
            for &nj in &neutrals {
                if nj == ni {
                    continue;
                }
                value += 2.0
                    * molalities[nj]
                    * resolved_pair(
                        &self.lambda,
                        pair_key(species[ni].id, species[nj].id),
                        temperature_k,
                    );
            }
            value += 2.0
                * molalities[ni]
                * resolved_pair(
                    &self.lambda,
                    pair_key(species[ni].id, species[ni].id),
                    temperature_k,
                );
            ln_gammas[ni] = value;
        }
        (ln_gammas, g_excess, ionic_strength)
    }
}

impl ActivityModel for PitzerActivity {
    fn name(&self) -> &'static str {
        "Pitzer"
    }

    fn valid_temperature_range(&self) -> (f64, f64) {
        self.temperature_range
    }

    fn accuracy(&self) -> AccuracyLabel {
        self.accuracy
    }

    fn ionic_strength_warning_threshold(&self) -> Option<f64> {
        self.ionic_strength_warning_mol_per_kg
    }

    fn ln_gamma_and_derivative(
        &self,
        temperature_k: f64,
        _ionic_strength_mol_per_kg: f64,
        _charge: i32,
    ) -> Result<(f64, f64), ActivityError> {
        let (min_k, max_k) = self.temperature_range;
        if temperature_k < min_k - 1.0e-9 || temperature_k > max_k + 1.0e-9 {
            return Err(ActivityError::UnsupportedTemperature {
                temperature_k,
                min_k,
                max_k,
            });
        }
        Err(ActivityError::InvalidParameter(
            "Pitzer requires the full composition-aware evaluate method".to_owned(),
        ))
    }

    fn evaluate(
        &self,
        temperature_k: f64,
        species: &[ActivitySpeciesInput<'_>],
        molalities: &[f64],
    ) -> Result<ActivityEvaluation, ActivityError> {
        let (min_k, max_k) = self.temperature_range;
        if temperature_k < min_k - 1.0e-9 || temperature_k > max_k + 1.0e-9 {
            return Err(ActivityError::UnsupportedTemperature {
                temperature_k,
                min_k,
                max_k,
            });
        }
        if species.len() != molalities.len() {
            return Err(ActivityError::InvalidParameter(
                "species/molality length mismatch".to_owned(),
            ));
        }
        for molality in molalities {
            if !molality.is_finite() || *molality < 0.0 {
                return Err(ActivityError::InvalidIonicStrength(*molality));
            }
        }
        let a_phi = self.a_phi_at(temperature_k)?;
        let (ln_gammas, g_excess, ionic_strength) =
            self.compute(temperature_k, a_phi, species, molalities);
        let mw = 0.018_015_28_f64;
        let total: f64 = molalities.iter().sum();
        let mut ln_aw = if ionic_strength == 0.0 {
            0.0
        } else {
            let mut dot = 0.0;
            for (m, gamma) in molalities.iter().zip(ln_gammas.iter()) {
                dot += m * gamma;
            }
            mw * (-total + g_excess - dot)
        };
        if ionic_strength == 0.0 {
            ln_aw = 0.0;
        }
        let count = species.len();
        let mut derivatives = vec![vec![0.0; count]; count];
        let mut water_derivatives = vec![0.0; count];
        for column in 0..count {
            let m = molalities[column];
            let h = 1.0e-6 * m.max(1.0e-3);
            let mut plus = molalities.to_vec();
            let mut minus = molalities.to_vec();
            plus[column] = m + h;
            minus[column] = (m - h).max(0.0);
            let denominator = plus[column] - minus[column];
            if denominator > 0.0 {
                let (plus_gammas, plus_g, _) = self.compute(temperature_k, a_phi, species, &plus);
                let (minus_gammas, minus_g, _) =
                    self.compute(temperature_k, a_phi, species, &minus);
                for row in 0..count {
                    derivatives[row][column] = (plus_gammas[row] - minus_gammas[row]) / denominator;
                }
                let water_value = |values: &[f64], gammas: &[f64], g: f64| -> f64 {
                    let total: f64 = values.iter().sum();
                    let mut dot = 0.0;
                    for (value, gamma) in values.iter().zip(gammas.iter()) {
                        dot += value * gamma;
                    }
                    mw * (-total + g - dot)
                };
                let plus_aw = water_value(&plus, &plus_gammas, plus_g);
                let minus_aw = water_value(&minus, &minus_gammas, minus_g);
                water_derivatives[column] = (plus_aw - minus_aw) / denominator;
            }
        }
        // Clamp tiny numerical drift near zero ionic strength.
        if ionic_strength == 0.0 {
            ln_aw = 0.0;
            water_derivatives.fill(0.0);
        }
        Ok(ActivityEvaluation {
            ln_gammas,
            d_ln_gamma_d_molality: derivatives,
            ionic_strength_mol_per_kg: ionic_strength,
            ln_water_activity: Some(ln_aw),
            d_ln_water_activity_d_molality: water_derivatives,
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::equilibrium::ActivityModel;

    fn nacl_species() -> Vec<ActivitySpeciesInput<'static>> {
        vec![
            ActivitySpeciesInput {
                id: "Na+",
                charge: 1,
            },
            ActivitySpeciesInput {
                id: "Cl-",
                charge: -1,
            },
        ]
    }

    fn nacl_charges() -> BTreeMap<String, i32> {
        let mut charges = BTreeMap::new();
        charges.insert("Na+".to_owned(), 1);
        charges.insert("Cl-".to_owned(), -1);
        charges
    }

    #[test]
    fn pitzer_nacl_one_molal_matches_reference_activity_coefficient() {
        let charges = nacl_charges();
        let interactions = vec![
            PitzerInteraction {
                kind: "b0".to_owned(),
                components: vec!["Na+".to_owned(), "Cl-".to_owned()],
                coefficients: vec![0.0765],
            },
            PitzerInteraction {
                kind: "b1".to_owned(),
                components: vec!["Na+".to_owned(), "Cl-".to_owned()],
                coefficients: vec![0.2664],
            },
            PitzerInteraction {
                kind: "c0".to_owned(),
                components: vec!["Na+".to_owned(), "Cl-".to_owned()],
                coefficients: vec![0.00127],
            },
        ];
        let model = PitzerActivity::new(
            1.2,
            &interactions,
            &charges,
            None,
            AccuracyLabel::Estimated,
            (298.15, 298.15),
        )
        .unwrap();
        let species = nacl_species();
        let evaluation = model.evaluate(298.15, &species, &[1.0, 1.0]).unwrap();
        let gamma_plus = evaluation.ln_gammas[0].exp();
        let gamma_minus = evaluation.ln_gammas[1].exp();
        assert!((gamma_plus - 0.654).abs() < 0.01, "gamma = {gamma_plus}");
        assert!((gamma_plus - gamma_minus).abs() < 1.0e-10);
        assert_eq!(evaluation.d_ln_gamma_d_molality.len(), 2);
        assert!(evaluation.d_ln_gamma_d_molality[0][0].is_finite());
        assert!(evaluation.ln_water_activity.unwrap() < 0.0);
        assert!(model.evaluate(303.15, &species, &[1.0, 1.0]).is_err());

        // Single-value records cannot claim a wider declared range.
        assert!(
            PitzerActivity::new(
                1.2,
                &interactions,
                &charges,
                None,
                AccuracyLabel::Estimated,
                (273.15, 373.15),
            )
            .is_err()
        );
    }

    #[test]
    fn pitzer_multi_coefficient_records_use_phreeqc_temperature_form() {
        let charges = nacl_charges();
        // Source coefficients from the approved pitzer.dat Cl-/Na+ records.
        let interactions = vec![
            PitzerInteraction {
                kind: "b0".to_owned(),
                components: vec!["Na+".to_owned(), "Cl-".to_owned()],
                coefficients: vec![7.534e-2, 9598.4, 35.48, -5.8731e-2, 1.798e-5, -5.0e5],
            },
            PitzerInteraction {
                kind: "b1".to_owned(),
                components: vec!["Na+".to_owned(), "Cl-".to_owned()],
                coefficients: vec![0.2769, 1.377e4, 46.8, -6.9512e-2, 2.0e-5, -7.4823e5],
            },
            PitzerInteraction {
                kind: "c0".to_owned(),
                components: vec!["Na+".to_owned(), "Cl-".to_owned()],
                coefficients: vec![1.48e-3, -120.5, -0.2081, 0.0, 1.166e-7, 11121.0],
            },
        ];
        let model = PitzerActivity::new(
            1.2,
            &interactions,
            &charges,
            None,
            AccuracyLabel::Unknown,
            (273.15, 373.15),
        )
        .unwrap();
        let species = nacl_species();
        let cold = model.evaluate(273.15, &species, &[1.0, 1.0]).unwrap();
        let reference = model.evaluate(298.15, &species, &[1.0, 1.0]).unwrap();
        let hot = model.evaluate(323.15, &species, &[1.0, 1.0]).unwrap();
        assert!(cold.ln_gammas[0].is_finite());
        assert!(reference.ln_gammas[0].is_finite());
        assert!(hot.ln_gammas[0].is_finite());
        assert!((cold.ln_gammas[0] - reference.ln_gammas[0]).abs() > 1.0e-6);
        assert!((hot.ln_gammas[0] - reference.ln_gammas[0]).abs() > 1.0e-6);
        assert!(model.evaluate(373.16, &species, &[1.0, 1.0]).is_err());
        let a_phi_25 = model.a_phi_at(298.15).unwrap();
        let a_phi_50 = model.a_phi_at(323.15).unwrap();
        assert!(a_phi_50 > a_phi_25);
    }
}
