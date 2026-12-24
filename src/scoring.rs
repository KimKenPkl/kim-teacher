//! Chấm điểm dạng 40-8-6: Phần I thang 5, Phần II thang 2, Phần III thang 3.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GradeInput {
    pub part1_correct: u32,            // 0..=40
    pub part2_correct_ideas: Vec<u32>, // 8 câu, mỗi câu 0..=4 ý đúng
    pub part3_correct: u32,            // 0..=6
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GradeResult {
    pub part1: f64,
    pub part2: f64,
    pub part3: f64,
    pub total: f64,
}

/// Bậc Phần II theo số ý đúng: 0 / 0,1 / 0,25 / 0,5 / 1 (tỉ lệ của điểm câu).
pub fn part2_fraction(correct_ideas: u32) -> f64 {
    match correct_ideas {
        0 => 0.0,
        1 => 0.1,
        2 => 0.25,
        3 => 0.5,
        _ => 1.0,
    }
}

pub fn grade_40_8_6(input: &GradeInput) -> GradeResult {
    let p1 = (input.part1_correct.min(40) as f64) * 5.0 / 40.0;
    let p2: f64 = input
        .part2_correct_ideas
        .iter()
        .take(8)
        .map(|&n| part2_fraction(n) * 2.0 / 8.0)
        .sum();
    let p3 = (input.part3_correct.min(6) as f64) * 3.0 / 6.0;
    GradeResult {
        part1: round2(p1),
        part2: round2(p2),
        part3: round2(p3),
        total: round2(p1 + p2 + p3),
    }
}

pub fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn perfect_score() {
        let r = grade_40_8_6(&GradeInput {
            part1_correct: 40,
            part2_correct_ideas: vec![4; 8],
            part3_correct: 6,
        });
        assert_eq!(r.total, 10.0);
    }
    #[test]
    fn sample_925() {
        // 36/40 Phần I = 4,5; Phần II 7 câu trọn + 1 câu 3 ý = 1,875; Phần III 6/6 = 3
        let r = grade_40_8_6(&GradeInput {
            part1_correct: 36,
            part2_correct_ideas: vec![4, 4, 4, 4, 4, 4, 4, 3],
            part3_correct: 6,
        });
        assert_eq!(r.total, 9.38);
    }
    #[test]
    fn zero_score() {
        let r = grade_40_8_6(&GradeInput {
            part1_correct: 0,
            part2_correct_ideas: vec![0; 8],
            part3_correct: 0,
        });
        assert_eq!(r.total, 0.0);
    }
}
