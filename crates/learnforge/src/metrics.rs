//! Metrics with explicit averaging modes.
//!
//! Every definition matches `scikit-learn`: precision is `TP / (TP + FP)`,
//! recall is `TP / (TP + FN)`, and a class with no predictions and no support
//! contributes `0.0` rather than `NaN`.

use crate::error::{Error, Result};
use crate::table::Table;

/// How per-class precision/recall/F1 are aggregated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Average {
    /// Report only the given class.
    Binary(usize),
    /// Unweighted mean over all classes.
    Macro,
    /// Aggregate the counts first, then compute one score.
    Micro,
    /// Mean weighted by each class's support.
    Weighted,
}

/// Fraction of exactly correct labels. Returns `0.0` for empty or mismatched
/// inputs so it can be used directly as a grid-search scorer.
#[must_use]
pub fn accuracy(y_true: &[usize], y_pred: &[usize]) -> f64 {
    if y_true.is_empty() || y_true.len() != y_pred.len() {
        return 0.0;
    }
    let correct = y_true
        .iter()
        .zip(y_pred)
        .filter(|(truth, prediction)| truth == prediction)
        .count();
    correct as f64 / y_true.len() as f64
}

/// Builds the confusion matrix `counts[truth][prediction]`.
///
/// # Errors
///
/// Returns [`Error::DimensionMismatch`] for unequal lengths,
/// [`Error::EmptyData`] for empty input and [`Error::InvalidLabel`] for a label
/// outside `0..n_classes`.
pub fn confusion_matrix(
    y_true: &[usize],
    y_pred: &[usize],
    n_classes: usize,
) -> Result<Vec<Vec<usize>>> {
    if y_true.is_empty() {
        return Err(Error::EmptyData);
    }
    if y_true.len() != y_pred.len() {
        return Err(Error::DimensionMismatch {
            expected: y_true.len(),
            found: y_pred.len(),
        });
    }
    let mut matrix = vec![vec![0_usize; n_classes]; n_classes];
    for (&truth, &prediction) in y_true.iter().zip(y_pred) {
        if truth >= n_classes {
            return Err(Error::InvalidLabel(truth));
        }
        if prediction >= n_classes {
            return Err(Error::InvalidLabel(prediction));
        }
        matrix[truth][prediction] += 1;
    }
    Ok(matrix)
}

/// Per-class precision, recall, F1 and support.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassificationReport {
    /// Precision per class, `TP / (TP + FP)`.
    pub precision: Vec<f64>,
    /// Recall per class, `TP / (TP + FN)`.
    pub recall: Vec<f64>,
    /// F1 per class.
    pub f1: Vec<f64>,
    /// Number of true samples per class.
    pub support: Vec<usize>,
}

fn per_class(matrix: &[Vec<usize>]) -> ClassificationReport {
    let k = matrix.len();
    let mut report = ClassificationReport {
        precision: vec![0.0; k],
        recall: vec![0.0; k],
        f1: vec![0.0; k],
        support: vec![0; k],
    };
    for class in 0..k {
        let true_positive = matrix[class][class];
        let predicted: usize = (0..k).map(|row| matrix[row][class]).sum();
        let actual: usize = matrix[class].iter().sum();
        report.support[class] = actual;
        if predicted > 0 {
            report.precision[class] = true_positive as f64 / predicted as f64;
        }
        if actual > 0 {
            report.recall[class] = true_positive as f64 / actual as f64;
        }
        if report.precision[class] + report.recall[class] > 0.0 {
            report.f1[class] = 2.0 * report.precision[class] * report.recall[class]
                / (report.precision[class] + report.recall[class]);
        }
    }
    report
}

/// Per-class precision, recall, F1 and support, indexed by class.
///
/// # Errors
///
/// Propagates [`confusion_matrix`] validation errors.
pub fn classification_report(
    y_true: &[usize],
    y_pred: &[usize],
    n_classes: usize,
) -> Result<ClassificationReport> {
    let matrix = confusion_matrix(y_true, y_pred, n_classes)?;
    Ok(per_class(&matrix))
}

/// Precision, recall and F1 with the requested averaging.
///
/// # Errors
///
/// Propagates [`confusion_matrix`] validation errors, and rejects
/// [`Average::Binary`] labels outside the label range.
pub fn precision_recall_f1(
    y_true: &[usize],
    y_pred: &[usize],
    average: Average,
) -> Result<(f64, f64, f64)> {
    let n_classes = y_true
        .iter()
        .chain(y_pred)
        .copied()
        .max()
        .map_or(1, |max| max + 1);
    let matrix = confusion_matrix(y_true, y_pred, n_classes)?;
    let report = per_class(&matrix);
    Ok(match average {
        Average::Binary(class) => {
            if class >= n_classes {
                return Err(Error::InvalidLabel(class));
            }
            (
                report.precision[class],
                report.recall[class],
                report.f1[class],
            )
        }
        Average::Macro => {
            let k = n_classes as f64;
            (
                report.precision.iter().sum::<f64>() / k,
                report.recall.iter().sum::<f64>() / k,
                report.f1.iter().sum::<f64>() / k,
            )
        }
        Average::Micro => {
            let mut true_positive = 0;
            let mut false_positive = 0;
            let mut false_negative = 0;
            for class in 0..n_classes {
                true_positive += matrix[class][class];
                false_positive += (0..n_classes).map(|row| matrix[row][class]).sum::<usize>()
                    - matrix[class][class];
                false_negative += matrix[class].iter().sum::<usize>() - matrix[class][class];
            }
            let precision = if true_positive + false_positive > 0 {
                true_positive as f64 / (true_positive + false_positive) as f64
            } else {
                0.0
            };
            let recall = if true_positive + false_negative > 0 {
                true_positive as f64 / (true_positive + false_negative) as f64
            } else {
                0.0
            };
            let f1 = if precision + recall > 0.0 {
                2.0 * precision * recall / (precision + recall)
            } else {
                0.0
            };
            (precision, recall, f1)
        }
        Average::Weighted => {
            let total: usize = report.support.iter().sum();
            if total == 0 {
                return Ok((0.0, 0.0, 0.0));
            }
            let weight = |values: &[f64]| -> f64 {
                values
                    .iter()
                    .zip(&report.support)
                    .map(|(value, count)| value * (*count as f64))
                    .sum::<f64>()
                    / total as f64
            };
            (
                weight(&report.precision),
                weight(&report.recall),
                weight(&report.f1),
            )
        }
    })
}

/// Convenience wrapper for macro-averaged F1.
///
/// Returns `0.0` for empty or mismatched inputs.
#[must_use]
pub fn f1_macro(y_true: &[usize], y_pred: &[usize]) -> f64 {
    precision_recall_f1(y_true, y_pred, Average::Macro).map_or(0.0, |(_, _, f1)| f1)
}

/// Area under the ROC curve for binary labels, computed from the
/// Mann–Whitney U statistic with mid-ranks for tied scores.
///
/// # Errors
///
/// Returns [`Error::EmptyData`], [`Error::DimensionMismatch`],
/// [`Error::InvalidLabel`] (labels must be 0 or 1), [`Error::NonFinite`] or
/// [`Error::NotEnoughClasses`] when only one class is present.
pub fn roc_auc(y_true: &[usize], scores: &[f64]) -> Result<f64> {
    if y_true.is_empty() {
        return Err(Error::EmptyData);
    }
    if y_true.len() != scores.len() {
        return Err(Error::DimensionMismatch {
            expected: y_true.len(),
            found: scores.len(),
        });
    }
    if scores.iter().any(|score| !score.is_finite()) {
        return Err(Error::NonFinite {
            column: "scores".to_string(),
        });
    }
    if let Some(&label) = y_true.iter().find(|&&label| label > 1) {
        return Err(Error::InvalidLabel(label));
    }
    let positives = y_true.iter().filter(|&&label| label == 1).count();
    let negatives = y_true.len() - positives;
    if positives == 0 || negatives == 0 {
        return Err(Error::NotEnoughClasses {
            found: usize::from(positives > 0),
        });
    }
    let mut pairs: Vec<(f64, usize)> = scores.iter().copied().zip(y_true.iter().copied()).collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut rank_sum = 0.0;
    let mut index = 0;
    while index < pairs.len() {
        let mut end = index + 1;
        while end < pairs.len() && pairs[end].0.total_cmp(&pairs[index].0).is_eq() {
            end += 1;
        }
        // Average of the 1-based ranks index+1 ..= end.
        let average_rank = (index + 1 + end) as f64 / 2.0;
        for pair in &pairs[index..end] {
            if pair.1 == 1 {
                rank_sum += average_rank;
            }
        }
        index = end;
    }
    let positives_f = positives as f64;
    let negatives_f = negatives as f64;
    let auc = (rank_sum - positives_f * (positives_f + 1.0) / 2.0) / (positives_f * negatives_f);
    Ok(auc.clamp(0.0, 1.0))
}

/// Mean negative log-likelihood of the true class.
///
/// # Errors
///
/// Returns [`Error::EmptyData`], [`Error::DimensionMismatch`],
/// [`Error::InvalidLabel`] or [`Error::InvalidParameter`] for a non-finite
/// probability.
pub fn log_loss(y_true: &[usize], probabilities: &[Vec<f64>]) -> Result<f64> {
    if y_true.is_empty() {
        return Err(Error::EmptyData);
    }
    if y_true.len() != probabilities.len() {
        return Err(Error::DimensionMismatch {
            expected: y_true.len(),
            found: probabilities.len(),
        });
    }
    let epsilon = 1e-15;
    let mut total = 0.0;
    for (&label, row) in y_true.iter().zip(probabilities) {
        if label >= row.len() {
            return Err(Error::InvalidLabel(label));
        }
        let probability = row[label];
        if !probability.is_finite() {
            return Err(Error::InvalidParameter(
                "probabilities must be finite".to_string(),
            ));
        }
        total -= probability.clamp(epsilon, 1.0 - epsilon).ln();
    }
    Ok(total / y_true.len() as f64)
}

/// Mean squared error. Returns `0.0` for empty or mismatched inputs.
#[must_use]
pub fn mse(y_true: &[f64], y_pred: &[f64]) -> f64 {
    if y_true.is_empty() || y_true.len() != y_pred.len() {
        return 0.0;
    }
    y_true
        .iter()
        .zip(y_pred)
        .map(|(truth, prediction)| {
            let delta = truth - prediction;
            delta * delta
        })
        .sum::<f64>()
        / y_true.len() as f64
}

/// Root mean squared error.
#[must_use]
pub fn rmse(y_true: &[f64], y_pred: &[f64]) -> f64 {
    mse(y_true, y_pred).sqrt()
}

/// Mean absolute error.
#[must_use]
pub fn mae(y_true: &[f64], y_pred: &[f64]) -> f64 {
    if y_true.is_empty() || y_true.len() != y_pred.len() {
        return 0.0;
    }
    y_true
        .iter()
        .zip(y_pred)
        .map(|(truth, prediction)| (truth - prediction).abs())
        .sum::<f64>()
        / y_true.len() as f64
}

/// Coefficient of determination. A constant target yields `1.0` when the
/// prediction is exact and `0.0` otherwise.
#[must_use]
pub fn r2(y_true: &[f64], y_pred: &[f64]) -> f64 {
    if y_true.is_empty() || y_true.len() != y_pred.len() {
        return 0.0;
    }
    let mean = y_true.iter().sum::<f64>() / y_true.len() as f64;
    let ss_res: f64 = y_true
        .iter()
        .zip(y_pred)
        .map(|(truth, prediction)| {
            let delta = truth - prediction;
            delta * delta
        })
        .sum();
    let ss_tot: f64 = y_true
        .iter()
        .map(|truth| {
            let delta = truth - mean;
            delta * delta
        })
        .sum();
    if ss_tot <= f64::EPSILON {
        return if ss_res <= f64::EPSILON { 1.0 } else { 0.0 };
    }
    1.0 - ss_res / ss_tot
}

/// Mean silhouette coefficient for a hard clustering.
///
/// # Errors
///
/// Returns [`Error::EmptyData`], [`Error::DimensionMismatch`],
/// [`Error::NotEnoughClasses`] when fewer than two clusters are present (or as
/// many clusters as points), [`Error::InvalidParameter`] for negative labels and
/// [`Error::NonFinite`] for non-finite features.
pub fn silhouette(x: &Table, labels: &[usize]) -> Result<f64> {
    if x.n_rows() == 0 {
        return Err(Error::EmptyData);
    }
    if x.n_rows() != labels.len() {
        return Err(Error::DimensionMismatch {
            expected: x.n_rows(),
            found: labels.len(),
        });
    }
    x.validate_finite()?;
    let n = x.n_rows();
    let n_clusters = labels.iter().copied().max().map_or(0, |max| max + 1);
    let mut sizes = vec![0_usize; n_clusters];
    for &label in labels {
        sizes[label] += 1;
    }
    let distinct = sizes.iter().filter(|&&size| size > 0).count();
    if distinct < 2 || distinct >= n {
        return Err(Error::NotEnoughClasses { found: distinct });
    }
    let mut total = 0.0;
    for row in 0..n {
        let values = x.row(row)?;
        let mut intra = 0.0;
        let mut intra_count = 0_usize;
        let mut inter = vec![0.0; n_clusters];
        let mut inter_count = vec![0_usize; n_clusters];
        for other in 0..n {
            if other == row {
                continue;
            }
            let candidate = x.row(other)?;
            let mut distance = 0.0;
            for (a, b) in values.iter().zip(&candidate) {
                let delta = a - b;
                distance += delta * delta;
            }
            let distance = distance.sqrt();
            let label = labels[other];
            if label == labels[row] {
                intra += distance;
                intra_count += 1;
            } else {
                inter[label] += distance;
                inter_count[label] += 1;
            }
        }
        let a = if intra_count > 0 {
            intra / intra_count as f64
        } else {
            0.0
        };
        let b = (0..n_clusters)
            .filter(|&cluster| cluster != labels[row] && inter_count[cluster] > 0)
            .map(|cluster| inter[cluster] / inter_count[cluster] as f64)
            .fold(f64::INFINITY, f64::min);
        if !b.is_finite() {
            continue;
        }
        let denominator = a.max(b);
        total += if denominator > 0.0 {
            (b - a) / denominator
        } else {
            0.0
        };
    }
    Ok(total / n as f64)
}
