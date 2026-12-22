pub fn resample_linear(input: &[f32], input_rate_hz: u32, output_rate_hz: u32) -> Vec<f32> {
    if input.is_empty() || input_rate_hz == 0 || output_rate_hz == 0 {
        return Vec::new();
    }
    if input_rate_hz == output_rate_hz {
        return input.to_vec();
    }

    let output_len =
        ((input.len() as u64) * u64::from(output_rate_hz) / u64::from(input_rate_hz)) as usize;
    let mut output = Vec::with_capacity(output_len);
    let ratio = input_rate_hz as f64 / output_rate_hz as f64;

    for output_index in 0..output_len {
        let source = output_index as f64 * ratio;
        let left_index = source.floor() as usize;
        let right_index = (left_index + 1).min(input.len() - 1);
        let fraction = (source - left_index as f64) as f32;
        let left = input[left_index.min(input.len() - 1)];
        let right = input[right_index];
        output.push(left + (right - left) * fraction);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::resample_linear;

    #[test]
    fn keeps_length_when_rates_match() {
        let input = vec![0.0, 0.5, 1.0];
        assert_eq!(resample_linear(&input, 16_000, 16_000), input);
    }

    #[test]
    fn halves_length_when_downsampling_by_two() {
        let input = vec![0.0, 1.0, 0.0, -1.0];
        let output = resample_linear(&input, 32_000, 16_000);
        assert_eq!(output.len(), 2);
    }
}
