//! k-means clustering with k-means++ initialisation.

use nalgebra::DMatrix;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::error::{Error, Result};
use crate::table::Table;

/// k-means clustering.
///
/// Initialisation uses the k-means++ D² sampling scheme with a seeded
/// `StdRng`, so repeated fits with the same seed choose the same centroids.
#[derive(Clone, Debug)]
pub struct KMeans {
    n_clusters: usize,
    max_iter: usize,
    tol: f64,
    n_init: usize,
    seed: u64,
    centroids: Option<DMatrix<f64>>,
    labels: Vec<usize>,
    inertia: f64,
    n_iter: usize,
}

impl Default for KMeans {
    fn default() -> Self {
        Self {
            n_clusters: 8,
            max_iter: 300,
            tol: 1e-4,
            n_init: 10,
            seed: 42,
            centroids: None,
            labels: Vec::new(),
            inertia: f64::INFINITY,
            n_iter: 0,
        }
    }
}

impl KMeans {
    /// Creates a k-means model with `k` clusters.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when `k` is zero.
    pub fn new(k: usize) -> Result<Self> {
        if k == 0 {
            return Err(Error::InvalidParameter(
                "n_clusters must be at least 1".to_string(),
            ));
        }
        Ok(Self {
            n_clusters: k,
            ..Self::default()
        })
    }

    /// Sets the iteration budget per initialisation.
    #[must_use]
    pub fn max_iter(mut self, iterations: usize) -> Self {
        self.max_iter = iterations.max(1);
        self
    }

    /// Sets the convergence threshold on centroid movement.
    #[must_use]
    pub fn tol(mut self, tolerance: f64) -> Self {
        self.tol = tolerance.max(0.0);
        self
    }

    /// Sets the number of independent k-means++ restarts.
    #[must_use]
    pub fn n_init(mut self, restarts: usize) -> Self {
        self.n_init = restarts.max(1);
        self
    }

    /// Sets the RNG seed.
    #[must_use]
    pub fn random_state(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// Sum of squared distances from each point to its centroid.
    #[must_use]
    pub fn inertia(&self) -> f64 {
        self.inertia
    }

    /// Cluster centroids, one row per cluster.
    #[must_use]
    pub fn centroids(&self) -> Option<&DMatrix<f64>> {
        self.centroids.as_ref()
    }

    /// Iterations used by the best run.
    #[must_use]
    pub fn n_iter(&self) -> usize {
        self.n_iter
    }

    /// Fits the model and returns the cluster labels.
    ///
    /// # Errors
    ///
    /// Propagates [`KMeans::fit`] errors.
    pub fn fit_predict(&mut self, x: &Table) -> Result<Vec<usize>> {
        self.fit(x)?;
        Ok(self.labels.clone())
    }

    /// Assigns samples to the nearest centroid.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFitted`] or a shape error.
    pub fn predict(&self, x: &Table) -> Result<Vec<usize>> {
        let centroids = self.centroids.as_ref().ok_or(Error::NotFitted)?;
        if x.n_cols() != centroids.ncols() {
            return Err(Error::DimensionMismatch {
                expected: centroids.ncols(),
                found: x.n_cols(),
            });
        }
        x.validate_finite()?;
        Ok((0..x.n_rows())
            .map(|row| {
                let values = x.row(row).unwrap_or_default();
                nearest(&values, centroids)
            })
            .collect())
    }

    /// Runs k-means.
    ///
    /// # Errors
    ///
    /// Returns an error for empty input, non-finite values or `k > n_samples`.
    pub fn fit(&mut self, x: &Table) -> Result<()> {
        if x.n_rows() == 0 || x.n_cols() == 0 {
            return Err(Error::EmptyData);
        }
        if self.n_clusters > x.n_rows() {
            return Err(Error::InvalidParameter(format!(
                "n_clusters ({}) exceeds the {} samples",
                self.n_clusters,
                x.n_rows()
            )));
        }
        x.validate_finite()?;
        let matrix = x.to_matrix();
        let mut best: Option<(f64, DMatrix<f64>, Vec<usize>, usize)> = None;
        for init in 0..self.n_init {
            let mut rng = StdRng::seed_from_u64(
                self.seed
                    .wrapping_add((init as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)),
            );
            let mut centroids = kmeans_plus_plus(&matrix, self.n_clusters, &mut rng);
            let mut labels = vec![0_usize; x.n_rows()];
            let mut iterations = 0;
            for iteration in 0..self.max_iter {
                labels = (0..x.n_rows())
                    .map(|row| {
                        let values: Vec<f64> = (0..x.n_cols()).map(|c| matrix[(row, c)]).collect();
                        nearest(&values, &centroids)
                    })
                    .collect();
                let updated = update_centroids(&matrix, &labels, self.n_clusters, &centroids);
                let shift = (0..self.n_clusters)
                    .map(|cluster| {
                        let mut total = 0.0;
                        for feature in 0..x.n_cols() {
                            let delta = updated[(cluster, feature)] - centroids[(cluster, feature)];
                            total += delta * delta;
                        }
                        total
                    })
                    .fold(0.0_f64, f64::max);
                centroids = updated;
                iterations = iteration + 1;
                if shift <= self.tol {
                    break;
                }
            }
            let inertia = inertia(&matrix, &labels, &centroids);
            let better = best
                .as_ref()
                .is_none_or(|(best_inertia, ..)| inertia < *best_inertia);
            if better {
                best = Some((inertia, centroids, labels, iterations));
            }
        }
        let (inertia, centroids, labels, iterations) =
            best.ok_or_else(|| Error::InvalidParameter("no k-means run completed".to_string()))?;
        self.centroids = Some(centroids);
        self.labels = labels;
        self.inertia = inertia;
        self.n_iter = iterations;
        Ok(())
    }
}

fn nearest(values: &[f64], centroids: &DMatrix<f64>) -> usize {
    let mut best = 0;
    let mut best_distance = f64::INFINITY;
    for cluster in 0..centroids.nrows() {
        let mut total = 0.0;
        for (feature, value) in values.iter().enumerate() {
            let delta = value - centroids[(cluster, feature)];
            total += delta * delta;
        }
        if total < best_distance {
            best_distance = total;
            best = cluster;
        }
    }
    best
}

fn kmeans_plus_plus(matrix: &DMatrix<f64>, k: usize, rng: &mut StdRng) -> DMatrix<f64> {
    let n = matrix.nrows();
    let p = matrix.ncols();
    let mut centroids = DMatrix::zeros(k, p);
    let first = rng.random_range(0..n);
    for feature in 0..p {
        centroids[(0, feature)] = matrix[(first, feature)];
    }
    let mut closest = vec![f64::INFINITY; n];
    for cluster in 1..k {
        let mut total = 0.0;
        for (row, nearest) in closest.iter_mut().enumerate() {
            let mut distance = 0.0;
            for feature in 0..p {
                let delta = matrix[(row, feature)] - centroids[(cluster - 1, feature)];
                distance += delta * delta;
            }
            *nearest = nearest.min(distance);
            total += *nearest;
        }
        let chosen = if total <= 0.0 {
            rng.random_range(0..n)
        } else {
            let mut target = rng.random::<f64>() * total;
            let mut chosen = n - 1;
            for (row, distance) in closest.iter().enumerate() {
                target -= *distance;
                if target <= 0.0 {
                    chosen = row;
                    break;
                }
            }
            chosen
        };
        for feature in 0..p {
            centroids[(cluster, feature)] = matrix[(chosen, feature)];
        }
    }
    centroids
}

fn update_centroids(
    matrix: &DMatrix<f64>,
    labels: &[usize],
    k: usize,
    previous: &DMatrix<f64>,
) -> DMatrix<f64> {
    let n = matrix.nrows();
    let p = matrix.ncols();
    let mut centroids = DMatrix::zeros(k, p);
    let mut counts = vec![0_usize; k];
    for row in 0..n {
        let cluster = labels[row];
        counts[cluster] += 1;
        for feature in 0..p {
            centroids[(cluster, feature)] += matrix[(row, feature)];
        }
    }
    for cluster in 0..k {
        if counts[cluster] == 0 {
            // Re-seed an empty cluster at the point farthest from its centroid.
            let mut farthest = 0;
            let mut farthest_distance = f64::NEG_INFINITY;
            for row in 0..n {
                let mut distance = 0.0;
                for feature in 0..p {
                    let delta = matrix[(row, feature)] - previous[(labels[row], feature)];
                    distance += delta * delta;
                }
                if distance > farthest_distance {
                    farthest_distance = distance;
                    farthest = row;
                }
            }
            for feature in 0..p {
                centroids[(cluster, feature)] = matrix[(farthest, feature)];
            }
            counts[cluster] = 1;
        } else {
            for feature in 0..p {
                centroids[(cluster, feature)] /= counts[cluster] as f64;
            }
        }
    }
    centroids
}

fn inertia(matrix: &DMatrix<f64>, labels: &[usize], centroids: &DMatrix<f64>) -> f64 {
    let mut total = 0.0;
    for row in 0..matrix.nrows() {
        let mut distance = 0.0;
        for feature in 0..matrix.ncols() {
            let delta = matrix[(row, feature)] - centroids[(labels[row], feature)];
            distance += delta * delta;
        }
        total += distance;
    }
    total
}
