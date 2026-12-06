//! Metric identities and hand-computed values.
#![allow(
    missing_docs,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]

use learnforge::Table;
use learnforge::metrics::{self, Average};

fn close(a: f64, b: f64, tolerance: f64) {
    assert!(
        (a - b).abs() <= tolerance,
        "expected {b}, got {a} (tolerance {tolerance})"
    );
}

#[test]
fn confusion_matrix_rows_sum_to_class_counts() {
    let truth = [0, 1, 2, 2, 0, 1, 1];
    let predicted = [0, 1, 2, 0, 1, 1, 2];
    let matrix = metrics::confusion_matrix(&truth, &predicted, 3).unwrap();
    for (class, row) in matrix.iter().enumerate() {
        let row_sum: usize = row.iter().sum();
        let expected = truth.iter().filter(|&&label| label == class).count();
        assert_eq!(row_sum, expected);
    }
    let total: usize = matrix.iter().flatten().sum();
    assert_eq!(total, truth.len());
}

#[test]
fn f1_identity_holds() {
    let truth = [0, 0, 1, 1, 1, 0, 1, 0];
    let predicted = [0, 1, 1, 1, 0, 0, 1, 0];
    let (precision, recall, f1) =
        metrics::precision_recall_f1(&truth, &predicted, Average::Binary(1)).unwrap();
    let expected = 2.0 * precision * recall / (precision + recall);
    close(f1, expected, 1e-12);
}

#[test]
fn hand_computed_auc() {
    // Scores in ascending order give labels 0, 1, 0, 1: ranks 1..4, positives at
    // ranks 2 and 4 => rank sum 6, AUC = (6 - 3) / 4 = 0.75.
    let truth = [0, 0, 1, 1];
    let scores = [0.1, 0.4, 0.35, 0.8];
    close(metrics::roc_auc(&truth, &scores).unwrap(), 0.75, 1e-12);

    // Perfect separation.
    let scores = [0.1, 0.2, 0.8, 0.9];
    close(metrics::roc_auc(&truth, &scores).unwrap(), 1.0, 1e-12);

    // Perfectly reversed.
    let scores = [0.9, 0.8, 0.2, 0.1];
    close(metrics::roc_auc(&truth, &scores).unwrap(), 0.0, 1e-12);

    // All tied scores => 0.5.
    let scores = [0.5, 0.5, 0.5, 0.5];
    close(metrics::roc_auc(&truth, &scores).unwrap(), 0.5, 1e-12);
}

#[test]
fn auc_is_invariant_to_monotone_score_transforms() {
    let truth = [0, 0, 0, 1, 1, 1, 0, 1];
    let scores = [0.1, 0.25, 0.3, 0.5, 0.55, 0.8, 0.2, 0.9];
    let base = metrics::roc_auc(&truth, &scores).unwrap();
    let scaled: Vec<f64> = scores.iter().map(|score| 2.0 * score + 3.0).collect();
    let exponential: Vec<f64> = scores.iter().map(|score| score.exp()).collect();
    close(metrics::roc_auc(&truth, &scaled).unwrap(), base, 1e-12);
    close(metrics::roc_auc(&truth, &exponential).unwrap(), base, 1e-12);
}

#[test]
fn averaging_modes_behave_as_documented() {
    let truth = [0, 0, 1, 1, 2, 2];
    let predicted = [0, 1, 1, 1, 2, 0];
    let (avg_precision, _avg_recall, avg_f1) =
        metrics::precision_recall_f1(&truth, &predicted, Average::Macro).unwrap();
    let (pooled_precision, pooled_recall, pooled_f1) =
        metrics::precision_recall_f1(&truth, &predicted, Average::Micro).unwrap();
    let (weighted_precision, _, _) =
        metrics::precision_recall_f1(&truth, &predicted, Average::Weighted).unwrap();

    // Micro precision == micro recall == micro F1 == accuracy for single-label.
    let accuracy = metrics::accuracy(&truth, &predicted);
    close(pooled_precision, accuracy, 1e-12);
    close(pooled_recall, accuracy, 1e-12);
    close(pooled_f1, accuracy, 1e-12);

    // Balanced support => macro and weighted agree here.
    close(avg_precision, weighted_precision, 1e-12);
    assert!((0.0..=1.0).contains(&avg_f1));
}

#[test]
fn log_loss_matches_hand_computation() {
    let truth = [0, 1];
    let probabilities = vec![vec![0.8, 0.2], vec![0.1, 0.9]];
    let expected = -(0.8_f64.ln() + 0.9_f64.ln()) / 2.0;
    close(
        metrics::log_loss(&truth, &probabilities).unwrap(),
        expected,
        1e-12,
    );
}

#[test]
fn regression_metrics_match_definitions() {
    let truth = [1.0, 2.0, 3.0];
    let predicted = [1.0, 2.0, 4.0];
    close(metrics::mse(&truth, &predicted), 1.0 / 3.0, 1e-12);
    close(
        metrics::rmse(&truth, &predicted),
        (1.0_f64 / 3.0).sqrt(),
        1e-12,
    );
    close(metrics::mae(&truth, &predicted), 1.0 / 3.0, 1e-12);
    // SS_res = 1, SS_tot = 2.
    close(metrics::r2(&truth, &predicted), 0.5, 1e-12);
}

#[test]
fn silhouette_is_high_for_separated_clusters() {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for index in 0..10 {
        let step = f64::from(index) * 0.01;
        left.push(step);
        right.push(10.0 + step);
    }
    let table = Table::new(
        vec!["x".to_string()],
        vec![left.into_iter().chain(right).collect()],
    )
    .unwrap();
    let labels: Vec<usize> = (0..10).map(|_| 0).chain((0..10).map(|_| 1)).collect();
    let score = metrics::silhouette(&table, &labels).unwrap();
    assert!(score > 0.99, "silhouette {score}");
}

#[test]
fn perfect_predictions_score_one() {
    let truth = [0, 1, 2, 2, 1, 0];
    close(metrics::accuracy(&truth, &truth), 1.0, 1e-12);
    assert!(metrics::f1_macro(&truth, &truth) > 0.999);
}
