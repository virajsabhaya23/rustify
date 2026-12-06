//! Property-based tests for metric and splitting identities.
#![allow(missing_docs, clippy::cast_precision_loss)]

mod common;

use learnforge::metrics::Average;
use learnforge::prelude::*;
use proptest::prelude::*;

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

proptest! {
    #[test]
    fn confusion_rows_match_class_counts(
        truth in prop::collection::vec(0_usize..3, 1..40),
        predictions in prop::collection::vec(0_usize..3, 1..40),
    ) {
        let n = truth.len().min(predictions.len());
        let truth = &truth[..n];
        let predictions = &predictions[..n];
        let matrix = metrics::confusion_matrix(truth, predictions, 3).unwrap();
        for (class, row_values) in matrix.iter().enumerate() {
            let row: usize = row_values.iter().sum();
            let expected = truth.iter().filter(|&&label| label == class).count();
            prop_assert_eq!(row, expected);
        }
        let total: usize = matrix.iter().flatten().sum();
        prop_assert_eq!(total, n);
    }

    #[test]
    fn accuracy_is_in_the_unit_interval(
        truth in prop::collection::vec(0_usize..4, 1..30),
        predictions in prop::collection::vec(0_usize..4, 1..30),
    ) {
        let n = truth.len().min(predictions.len());
        let score = metrics::accuracy(&truth[..n], &predictions[..n]);
        prop_assert!((0.0..=1.0).contains(&score));
        prop_assert!(close(score, 1.0, 1e-12) == (truth[..n] == predictions[..n]));
    }

    #[test]
    fn standard_scaler_standardises(values in prop::collection::vec(-100.0f64..100.0, 4..40)) {
        let table = Table::new(vec!["x".to_string()], vec![values]).unwrap();
        let mut scaler = StandardScaler::default();
        let scaled = scaler.fit_transform(&table).unwrap();
        let output = scaled.column("x").unwrap();
        let mean = output.iter().sum::<f64>() / output.len() as f64;
        let variance = output.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>()
            / output.len() as f64;
        prop_assert!(close(mean, 0.0, 1e-9));
        prop_assert!(close(variance, 1.0, 1e-9));
    }

    #[test]
    fn folds_partition_the_data(n in 5_usize..40, k in 2_usize..5) {
        let k = k.min(n);
        let y: Vec<usize> = (0..n).map(|index| index % 3).collect();
        let cv = KFold::new(k).unwrap().shuffle(true).random_state(7);
        let folds = cv.split(&y).unwrap();
        let mut seen = vec![0_usize; n];
        for (train, test) in &folds {
            prop_assert!(!test.is_empty());
            prop_assert!(!train.is_empty());
            for &index in test {
                seen[index] += 1;
            }
            for &index in train {
                prop_assert!(!test.contains(&index));
            }
        }
        prop_assert!(seen.iter().all(|count| *count == 1));
    }

    #[test]
    fn auc_is_invariant_to_affine_score_transforms(
        scores in prop::collection::vec(0.0f64..1.0, 4..40),
    ) {
        let truth: Vec<usize> = (0..scores.len()).map(|index| index % 2).collect();
        let base = metrics::roc_auc(&truth, &scores).unwrap();
        let transformed: Vec<f64> = scores.iter().map(|score| 3.0 * score + 0.5).collect();
        let other = metrics::roc_auc(&truth, &transformed).unwrap();
        prop_assert!(close(base, other, 1e-12));
        prop_assert!((0.0..=1.0).contains(&base));
    }

    #[test]
    fn precision_recall_f1_stay_in_range(
        truth in prop::collection::vec(0_usize..3, 2..30),
        predictions in prop::collection::vec(0_usize..3, 2..30),
    ) {
        let n = truth.len().min(predictions.len());
        for average in [Average::Macro, Average::Micro, Average::Weighted] {
            let (p, r, f) = metrics::precision_recall_f1(&truth[..n], &predictions[..n], average).unwrap();
            prop_assert!((0.0..=1.0).contains(&p));
            prop_assert!((0.0..=1.0).contains(&r));
            prop_assert!((0.0..=1.0).contains(&f));
        }
    }

    #[test]
    fn min_max_scaler_maps_into_range(values in prop::collection::vec(-50.0f64..50.0, 4..30)) {
        let table = Table::new(vec!["x".to_string()], vec![values]).unwrap();
        let mut scaler = MinMaxScaler::new();
        let scaled = scaler.fit_transform(&table).unwrap();
        for value in scaled.column("x").unwrap() {
            prop_assert!((-1e-12..=1.0 + 1e-12).contains(value));
        }
    }

    #[test]
    fn blob_models_learn(n_per_class in 15_usize..25) {
        let (x, y) = common::blobs(n_per_class, 2, 42);
        let mut model = KNeighborsClassifier::new().n_neighbors(3);
        model.fit(&x, &y).unwrap();
        let accuracy = metrics::accuracy(&y, &model.predict(&x).unwrap());
        prop_assert!(accuracy > 0.93, "accuracy {}", accuracy);
    }
}
