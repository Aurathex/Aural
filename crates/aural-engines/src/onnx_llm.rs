//! Small local language models exported to ONNX for AI cleanup, run by the same ONNX
//! Runtime as the speech models. Expected folder: `config.json`, `tokenizer.json` and
//! either `model.onnx` (Qwen2 and Qwen3; `model_int8.onnx` also works) or Gemma 4's pair,
//! `embed_tokens_q4.onnx` with `decoder_model_merged_q4.onnx`.
//!
//! Greedy decoding with a key/value cache; generation stops at the end-of-turn token or
//! the token limit. The prompt is the model's own chat format with a system message.

use crate::TextModel;
use anyhow::{anyhow, bail, Context, Result};
use ndarray::{Array2, ArrayD, Axis, IxDyn, Slice};
use ort::session::Session;
use ort::value::{DynValue, Value};
use std::borrow::Cow;
use std::path::Path;

pub struct Llm {
    session: Session,
    tokenizer: tokenizers::Tokenizer,
    /// Gemma's separate token-embedding graph.
    embed: Option<Session>,
    /// Each key/value cache input and its empty shape.
    past: Vec<(String, Vec<usize>)>,
    stop: Vec<u32>,
    label: String,
    model_type: Option<String>,
    inputs: Vec<String>,
    /// The last prompt and its key/value cache: the instructions and examples are the
    /// same every time, so the next prompt only computes what follows the shared part.
    prefix: Option<(Vec<i64>, Vec<DynValue>)>,
}

/// How many leading tokens two prompts share, leaving at least one new token to run.
pub fn reusable(previous: &[i64], next: &[i64]) -> usize {
    let same = previous
        .iter()
        .zip(next)
        .take_while(|(a, b)| a == b)
        .count();
    same.min(next.len().saturating_sub(1))
}

fn open(path: &Path, threads: usize) -> Result<Session> {
    transcribe_rs::onnx::session::create_session_with_threads(path, threads.max(1))
        .map_err(|e| anyhow!("{e}"))
        .with_context(|| format!("loading {}", path.display()))
}

fn read_json(path: &Path) -> Result<serde_json::Value> {
    serde_json::from_str(
        &std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?,
    )
    .with_context(|| format!("parsing {}", path.display()))
}

/// The empty shape of a `[batch, heads, past length, head size]` cache input.
pub fn empty_past(shape: &[i64]) -> Option<Vec<usize>> {
    match *shape {
        [_, heads, _, size] if heads > 0 && size > 0 => {
            Some(vec![1, heads as usize, 0, size as usize])
        }
        _ => None,
    }
}

/// `eos_token_id` of `generation_config.json`: one id or several.
pub fn eos_ids(config: &serde_json::Value) -> Vec<u32> {
    let id = |v: &serde_json::Value| v.as_u64().and_then(|v| u32::try_from(v).ok());
    match config.get("eos_token_id") {
        Some(serde_json::Value::Array(ids)) => ids.iter().filter_map(id).collect(),
        Some(one) => id(one).into_iter().collect(),
        None => Vec::new(),
    }
}

pub fn load(dir: &Path, threads: usize) -> Result<Box<dyn TextModel>> {
    let config = read_json(&dir.join("config.json"))?;
    let embed_file = dir.join("embed_tokens_q4.onnx");
    let (embed, model) = if embed_file.exists() {
        (
            Some(open(&embed_file, threads)?),
            dir.join("decoder_model_merged_q4.onnx"),
        )
    } else {
        let model = ["model.onnx", "model_int8.onnx"]
            .iter()
            .map(|f| dir.join(f))
            .find(|p| p.exists())
            .ok_or_else(|| anyhow!("no model.onnx in {}", dir.display()))?;
        (None, model)
    };
    let session = open(&model, threads)?;
    let tokenizer = tokenizers::Tokenizer::from_file(dir.join("tokenizer.json"))
        .map_err(|e| anyhow!("{e}"))
        .context("reading tokenizer.json")?;
    let mut stop = ["<|im_end|>", "<|endoftext|>", "<turn|>"]
        .iter()
        .filter_map(|t| tokenizer.token_to_id(t))
        .collect::<Vec<_>>();
    if let Ok(generation) = read_json(&dir.join("generation_config.json")) {
        stop.extend(eos_ids(&generation));
    }
    if stop.is_empty() {
        bail!("the tokenizer has no end-of-turn token");
    }
    let inputs: Vec<String> = session
        .inputs()
        .iter()
        .map(|i| i.name().to_owned())
        .collect();
    let past = session
        .inputs()
        .iter()
        .filter(|i| i.name().starts_with("past_key_values."))
        .map(|i| {
            i.dtype()
                .tensor_shape()
                .and_then(|s| empty_past(s))
                .map(|s| (i.name().to_owned(), s))
                .ok_or_else(|| anyhow!("unexpected shape for {}", i.name()))
        })
        .collect::<Result<Vec<_>>>()?;
    let model_type = config
        .get("model_type")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let label = config
        .get("_name_or_path")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .or_else(|| model_type.clone())
        .unwrap_or_else(|| "text model".to_owned());
    Ok(Box::new(Llm {
        session,
        tokenizer,
        embed,
        past,
        stop,
        label,
        model_type,
        inputs,
        prefix: None,
    }))
}

/// The Qwen2 chat format: system message, example turns, then the real request.
pub fn chat_prompt(system: &str, examples: &[(String, String)], user: &str) -> String {
    let mut p = format!("<|im_start|>system\n{system}<|im_end|>\n");
    for (q, a) in examples {
        p.push_str(&format!(
            "<|im_start|>user\n{q}<|im_end|>\n<|im_start|>assistant\n{a}<|im_end|>\n"
        ));
    }
    p.push_str(&format!(
        "<|im_start|>user\n{user}<|im_end|>\n<|im_start|>assistant\n"
    ));
    p
}

/// Gemma 4's chat format.
pub fn gemma_prompt(system: &str, examples: &[(String, String)], user: &str) -> String {
    let turn = |role: &str, text: &str| format!("<|turn>{role}\n{text}<turn|>\n");
    let mut p = format!("<bos>{}", turn("system", system));
    for (q, a) in examples {
        p.push_str(&turn("user", q));
        p.push_str(&turn("model", a));
    }
    p.push_str(&turn("user", user));
    p.push_str("<|turn>model\n");
    p
}

/// The prompt for a model family (`model_type` in config.json). Qwen3 would first
/// "think" aloud; its own template turns that off with an empty thinking block.
pub fn chat_prompt_for(
    model_type: Option<&str>,
    system: &str,
    examples: &[(String, String)],
    user: &str,
) -> String {
    if model_type.is_some_and(|t| t.starts_with("gemma4")) {
        return gemma_prompt(system, examples, user);
    }
    let mut p = chat_prompt(system, examples, user);
    if model_type == Some("qwen3") {
        p.push_str("<think>\n\n</think>\n\n");
    }
    p
}

/// The first `keep` tokens of a key/value cache.
fn first_tokens(cache: &[DynValue], keep: usize) -> Result<Vec<DynValue>> {
    cache
        .iter()
        .map(|c| {
            let all = c.try_extract_array::<f32>()?;
            let part = all.slice_axis(Axis(2), Slice::from(..keep)).to_owned();
            Ok(Value::from_array(part)?.into_dyn())
        })
        .collect()
}

impl Llm {
    fn empty_cache(&self) -> Result<Vec<DynValue>> {
        self.past
            .iter()
            .map(|(_, shape)| {
                let empty = ArrayD::<f32>::zeros(IxDyn(shape));
                Ok(Value::from_array(empty)?.into_dyn())
            })
            .collect()
    }

    /// Run `ids` after `past_len` cached tokens: the next token and the new cache, which
    /// stays in ONNX Runtime's own memory (it is tens of megabytes; copying it for every
    /// token costs time and memory).
    fn step(
        &mut self,
        ids: &[i64],
        past_len: usize,
        cache: &[DynValue],
    ) -> Result<(i64, Vec<DynValue>)> {
        let n = ids.len();
        let total = past_len + n;
        let ids = Array2::from_shape_vec((1, n), ids.to_vec())?;
        let mut feed: Vec<(Cow<'_, str>, ort::session::SessionInputValue<'_>)> = vec![(
            "attention_mask".into(),
            ort::value::Value::from_array(Array2::<i64>::ones((1, total)))?
                .into_dyn()
                .into(),
        )];
        let ids = ort::value::Value::from_array(ids)?.into_dyn();
        match self.embed.as_mut() {
            Some(embed) => {
                let mut out = embed.run(vec![("input_ids", ids)])?;
                for name in ["inputs_embeds", "per_layer_inputs"] {
                    let t = out
                        .remove(name)
                        .ok_or_else(|| anyhow!("no {name} output"))?;
                    feed.push((name.into(), t.into()));
                }
            }
            None => feed.push(("input_ids".into(), ids.into())),
        }
        if self.inputs.iter().any(|i| i == "position_ids") {
            let pos: Vec<i64> = (past_len as i64..total as i64).collect();
            feed.push((
                "position_ids".into(),
                ort::value::Value::from_array(Array2::from_shape_vec((1, n), pos)?)?
                    .into_dyn()
                    .into(),
            ));
        }
        if self.inputs.iter().any(|i| i == "num_logits_to_keep") {
            feed.push((
                "num_logits_to_keep".into(),
                ort::value::Value::from_array(ndarray::arr0(1i64))?
                    .into_dyn()
                    .into(),
            ));
        }
        for ((name, _), tensor) in self.past.iter().zip(cache) {
            feed.push((name.as_str().into(), tensor.into()));
        }
        let mut out = self.session.run(feed)?;
        let logits = out
            .get("logits")
            .ok_or_else(|| anyhow!("no logits output"))?
            .try_extract_array::<f32>()?;
        let last = logits.slice(ndarray::s![0, logits.shape()[1] - 1, ..]);
        let next = last
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i as i64)
            .ok_or_else(|| anyhow!("empty logits"))?;
        let cache = self
            .past
            .iter()
            .map(|(name, _)| {
                let present = name.replacen("past_key_values", "present", 1);
                out.remove(present.as_str())
                    .ok_or_else(|| anyhow!("no {present} output"))
            })
            .collect::<Result<_>>()?;
        Ok((next, cache))
    }

    /// The answer's tokens. `prompt_cache` is the cache right after the prompt, kept for
    /// the next request.
    fn answer(
        &mut self,
        prompt: &[i64],
        reused: usize,
        start: &[DynValue],
        max_tokens: usize,
        prompt_cache: &mut Vec<DynValue>,
    ) -> Result<Vec<u32>> {
        let (mut next, cache) = self.step(&prompt[reused..], reused, start)?;
        *prompt_cache = cache;
        let mut cache: Option<Vec<DynValue>> = None;
        let mut out: Vec<u32> = Vec::new();
        for past in (prompt.len()..).take(max_tokens) {
            let token = u32::try_from(next)?;
            if self.stop.contains(&token) {
                return Ok(out);
            }
            out.push(token);
            if out.len() == max_tokens {
                break;
            }
            let (token, new) =
                self.step(&[next], past, cache.as_deref().unwrap_or(prompt_cache))?;
            next = token;
            cache = Some(new);
        }
        bail!("the writing helper reached its output limit; select a shorter passage")
    }
}

impl TextModel for Llm {
    fn label(&self) -> String {
        self.label.clone()
    }

    fn generate(
        &mut self,
        system: &str,
        examples: &[(String, String)],
        user: &str,
        max_tokens: usize,
    ) -> Result<String> {
        let prompt = chat_prompt_for(self.model_type.as_deref(), system, examples, user);
        let enc = self
            .tokenizer
            .encode(prompt.as_str(), false)
            .map_err(|e| anyhow!("{e}"))?;
        let prompt_ids: Vec<i64> = enc.get_ids().iter().map(|&i| i64::from(i)).collect();
        let (reused, start) = match self.prefix.take() {
            Some((prev, cache)) => {
                let keep = reusable(&prev, &prompt_ids);
                (keep, first_tokens(&cache, keep)?)
            }
            None => (0, self.empty_cache()?),
        };
        let mut prompt_cache = Vec::new();
        let answer = self.answer(&prompt_ids, reused, &start, max_tokens, &mut prompt_cache);
        if !prompt_cache.is_empty() {
            self.prefix = Some((prompt_ids, prompt_cache));
        }
        let out = answer?;
        self.tokenizer
            .decode(&out, true)
            .map_err(|e| anyhow!("{e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_prompt_start_is_reused_but_one_token_is_always_run() {
        assert_eq!(reusable(&[1, 2, 3, 4], &[1, 2, 3, 9, 9]), 3);
        assert_eq!(reusable(&[1, 2, 3], &[1, 2, 3]), 2);
        assert_eq!(reusable(&[], &[5]), 0);
        assert_eq!(reusable(&[7], &[8, 9]), 0);
    }

    #[test]
    fn a_cached_prompt_is_cut_to_its_first_tokens() {
        let _ort = crate::test_support::ort_lock();
        // Two heads, three cached tokens, one number each.
        let all = ndarray::Array4::from_shape_vec((1, 2, 3, 1), vec![1f32, 2., 3., 4., 5., 6.]);
        let cache = vec![Value::from_array(all.unwrap()).unwrap().into_dyn()];
        let cut = first_tokens(&cache, 2).unwrap();
        let cut = cut[0].try_extract_array::<f32>().unwrap();
        assert_eq!(cut.shape(), [1, 2, 2, 1]);
        assert_eq!(cut.iter().copied().collect::<Vec<_>>(), [1., 2., 4., 5.]);
    }

    #[test]
    fn qwen3_answers_start_after_an_empty_thinking_block_and_others_do_not() {
        let p = chat_prompt_for(Some("qwen3"), "s", &[("q".into(), "a".into())], "hi");
        assert!(p.ends_with("<|im_start|>assistant\n<think>\n\n</think>\n\n"));
        // Example answers are plain turns, as in Qwen3's own chat template.
        assert!(p.contains("<|im_start|>assistant\na<|im_end|>"));
        let q2 = chat_prompt_for(Some("qwen2"), "s", &[], "hi");
        assert_eq!(q2, chat_prompt("s", &[], "hi"));
    }

    #[test]
    fn prompt_uses_the_chat_format_with_the_system_message_first() {
        let p = chat_prompt("be brief", &[("q".into(), "a".into())], "hi");
        assert!(p.contains("<|im_start|>user\nq<|im_end|>\n<|im_start|>assistant\na<|im_end|>"));
        assert!(p.starts_with("<|im_start|>system\nbe brief<|im_end|>"));
        assert!(p.ends_with("<|im_start|>assistant\n"));
    }

    #[test]
    fn gemma_prompts_use_its_turns_with_no_thinking_block() {
        let p = chat_prompt_for(Some("gemma4"), "SYS", &[("Q1".into(), "A1".into())], "Q2");
        assert_eq!(
            p,
            "<bos><|turn>system\nSYS<turn|>\n<|turn>user\nQ1<turn|>\n<|turn>model\nA1<turn|>\n\
             <|turn>user\nQ2<turn|>\n<|turn>model\n"
        );
    }

    #[test]
    fn cache_shapes_and_stop_tokens_come_from_the_model_files() {
        assert_eq!(empty_past(&[-1, 1, -1, 256]), Some(vec![1, 1, 0, 256]));
        assert_eq!(empty_past(&[-1, -1, -1, 64]), None);
        assert_eq!(
            eos_ids(&serde_json::json!({"eos_token_id": [1, 106, 50]})),
            vec![1, 106, 50]
        );
        assert_eq!(eos_ids(&serde_json::json!({"eos_token_id": 7})), vec![7]);
        assert!(eos_ids(&serde_json::json!({})).is_empty());
    }

    /// Real model (AURAL_TEST_LLM_DIR): tidies a dictation and passes Aural's check.
    /// Run with `--features onnx -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn a_small_local_model_tidies_a_dictation() {
        let _ort = crate::test_support::ort_lock();
        crate::onnx_accel::select(crate::Backend::Cpu).unwrap();
        let dir = std::env::var("AURAL_TEST_LLM_DIR").expect("AURAL_TEST_LLM_DIR");
        let t0 = std::time::Instant::now();
        let mut m = load(Path::new(&dir), 4).unwrap();
        let load_ms = t0.elapsed().as_millis();
        let system = std::env::var("AURAL_TEST_LLM_SYSTEM").unwrap_or_else(|_| {
            "You tidy up dictated text. Fix punctuation and capitals and remove \
             hesitations (um, uh). Keep the words and meaning. Reply with the tidied text only."
                .into()
        });
        let examples = vec![
            (
                "<dictation>uh can you send me the report by tuesday</dictation>".to_string(),
                "Can you send me the report by Tuesday?".to_string(),
            ),
            (
                "<dictation>what time is it in tokyo right now</dictation>".to_string(),
                "What time is it in Tokyo right now?".to_string(),
            ),
        ];
        let t1 = std::time::Instant::now();
        let text = m
            .generate(
                &system,
                &examples,
                "<dictation>um so the meeting is at 3pm on friday uh in room 204</dictation>",
                64,
            )
            .unwrap();
        eprintln!(
            "{}: load {load_ms} ms, generate {} ms: {text}",
            m.label(),
            t1.elapsed().as_millis()
        );
        let said = text.to_lowercase().replace(' ', "");
        assert!(said.contains("3pm") && said.contains("204"), "{text}");
    }
}
