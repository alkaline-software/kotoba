#!/usr/bin/env Rscript
# The speech models side by side, on speech with a written answer.
#
#   Rscript scripts/speech-bench.R <work folder> [model key ...]
#
# Sets, fetched into <work>/data the first time:
#   mixed  ASCEND's test split (CC BY-SA 4.0), Mandarin with English words in
#          the sentence, as people speak it; short, unscripted
#   zh-c   ASCEND, Mandarin alone, the same speakers
#   en-c   ASCEND, English alone, the same speakers
#   en zh ja  FLEURS's dev split (CC BY 4.0), read sentences
# Each model runs in a home of its own (<work>/home as KOTOBA_HOME), downloaded
# there if missing, never the person's. `kotoba-core dictate bench` writes each
# clip down as heard, with no terms. Scored as an error rate over tokens: an
# English word is one, and so is each Chinese, Japanese or Korean character
# (the mixed error rate of code-switching papers). Both sides are lowercased,
# put in simplified characters, and stripped of punctuation and fillers.
# Times are each clip's alone, after a warm-up, with the model loaded.

suppressPackageStartupMessages({
  library(jsonlite)
  library(stringi)
})

# In the C locale write.table turns every character outside ASCII into <U+...>.
invisible(Sys.setlocale("LC_ALL", "en_US.UTF-8"))

args <- commandArgs(trailingOnly = TRUE)
if (length(args) < 1) stop("usage: speech-bench.R <work folder> [model key ...]")
work <- normalizePath(args[1], mustWork = FALSE)
keys <- if (length(args) > 1) args[-1] else c("qwen3-asr-1.7b", "cohere-transcribe-2", "qwen3-asr-0.6b", "whisper-large-v3-turbo", "cohere-transcribe-2-nano", "whisper-small")
root <- normalizePath(file.path(dirname(sub("^--file=", "", grep("^--file=", commandArgs(FALSE), value = TRUE))), ".."))
cli <- file.path(root, "target/debug/kotoba-core")
if (!file.exists(cli)) stop("build it first: cargo build -p kotoba-core")
data <- file.path(work, "data")
dir.create(file.path(data, "wav"), recursive = TRUE, showWarnings = FALSE)
dir.create(file.path(work, "results"), showWarnings = FALSE)
manifest_file <- file.path(data, "manifest.tsv")

# One channel at 16 kHz in 16 bits, its loudest at -3 dB, as a microphone's
# gain would set it: some of FLEURS's clips peak under -50 dB, below what
# Kotoba takes for a voice (`speech_span`), and every model was handed nothing.
to_wav <- function(from, to) {
  probe <- system2("ffmpeg", c("-nostdin", "-i", shQuote(from), "-af", "volumedetect", "-f", "null", "-"), stdout = TRUE, stderr = TRUE)
  peak <- as.numeric(sub(".*max_volume: (-?[0-9.]+) dB.*", "\\1", grep("max_volume", probe, value = TRUE)))
  gain <- sprintf("volume=%.1fdB", -3 - peak)
  status <- system2("ffmpeg", c("-nostdin", "-loglevel", "error", "-y", "-i", shQuote(from), "-af", gain, "-ac", "1", "-ar", "16000", "-sample_fmt", "s16", shQuote(to)))
  if (status != 0) stop("ffmpeg could not read ", from)
}

fetch_ascend <- function() {
  rows <- list()
  for (offset in seq(0, 1300, by = 100)) {
    url <- sprintf("https://datasets-server.huggingface.co/rows?dataset=CAiRE/ASCEND&config=main&split=test&offset=%d&length=100", offset)
    page <- fromJSON(url, simplifyVector = FALSE)
    for (r in page$rows) {
      x <- r$row
      rows[[length(rows) + 1]] <- data.frame(id = x$id, lang = x$language, duration = x$duration, ref = x$transcription, src = x$audio[[1]]$src)
    }
  }
  all <- do.call(rbind, rows)
  all <- all[all$duration >= 1 & !grepl("[UNK]", all$ref, fixed = TRUE), ]
  set.seed(7)
  pick <- function(lang, n) {
    x <- all[all$lang == lang, ]
    x[sort(sample(nrow(x), min(n, nrow(x)))), ]
  }
  chosen <- rbind(pick("mixed", 100), pick("zh", 30), pick("en", 30))
  chosen$set <- c(mixed = "mixed", zh = "zh-c", en = "en-c")[chosen$lang]
  chosen$wav <- file.path(data, "wav", paste0("ascend-", chosen$id, ".wav"))
  for (i in seq_len(nrow(chosen))) {
    tmp <- tempfile(fileext = ".wav")
    download.file(chosen$src[i], tmp, quiet = TRUE, mode = "wb")
    to_wav(tmp, chosen$wav[i])
    unlink(tmp)
  }
  chosen[, c("set", "id", "duration", "ref", "wav")]
}

fetch_fleurs <- function(config, set, n = 40) {
  dir <- file.path(data, "fleurs", config)
  dir.create(dir, recursive = TRUE, showWarnings = FALSE)
  base <- sprintf("https://huggingface.co/datasets/google/fleurs/resolve/main/data/%s", config)
  tsv <- file.path(dir, "dev.tsv")
  if (!file.exists(tsv)) download.file(file.path(base, "dev.tsv"), tsv, quiet = TRUE)
  if (!dir.exists(file.path(dir, "dev"))) {
    tar <- file.path(dir, "dev.tar.gz")
    download.file(file.path(base, "audio/dev.tar.gz"), tar, quiet = TRUE, mode = "wb")
    untar(tar, exdir = dir)
    unlink(tar)
  }
  t <- read.delim(tsv, header = FALSE, quote = "", col.names = c("id", "file", "raw", "norm", "chars", "samples", "gender"), encoding = "UTF-8")
  t <- t[!duplicated(t$id), ]
  set.seed(7)
  t <- t[sort(sample(nrow(t), n)), ]
  wav <- file.path(data, "wav", sprintf("fleurs-%s-%s", config, t$file))
  for (i in seq_len(nrow(t))) to_wav(file.path(dir, "dev", t$file[i]), wav[i])
  data.frame(set = set, id = as.character(t$id), duration = t$samples / 16000, ref = t$raw, wav = wav)
}

if (!file.exists(manifest_file)) {
  message("fetching the sets")
  manifest <- rbind(fetch_ascend(), fetch_fleurs("en_us", "en"), fetch_fleurs("cmn_hans_cn", "zh"), fetch_fleurs("ja_jp", "ja"))
  write.table(manifest, manifest_file, sep = "\t", quote = FALSE, row.names = FALSE)
}
manifest <- read.delim(manifest_file, quote = "", stringsAsFactors = FALSE, encoding = "UTF-8")

home <- file.path(work, "home")
dir.create(file.path(home, "models"), recursive = TRUE, showWarnings = FALSE)
run <- function(key) {
  out <- file.path(work, "results", paste0(key, ".tsv"))
  if (file.exists(out)) return(out)
  env <- paste0("KOTOBA_HOME=", home)
  listed <- system2(cli, c("dictate", "models"), stdout = TRUE, env = env)
  if (!any(grepl(paste0("^", key, " .*  downloaded$"), listed))) system2(cli, c("dictate", "download", key), env = env)
  message("running ", key)
  # The first clip twice: its first run is the warm-up.
  lines <- system2(cli, c("dictate", "bench", key, shQuote(c(manifest$wav[1], manifest$wav))), stdout = TRUE, env = env)
  writeLines(lines[-1], out)
  out
}

# Tokens: an English word is one, each CJK character one.
# 呃 嗯 えー あの, written as escapes so the script reads the same in any locale.
fillers <- c("\u5443", "\u55ef", "um", "uh", "uhm", "erm", "hmm", "mm", "eh", "\u3048\u30fc", "\u3042\u306e")
tokens <- function(s) {
  s <- stri_trans_general(s, "Traditional-Simplified")
  s <- stri_trans_nfkc(stri_trans_tolower(s))
  s <- stri_replace_all_regex(s, "[\\p{P}\\p{S}]", " ")
  s <- stri_replace_all_regex(s, "([\\p{Han}\\p{Hiragana}\\p{Katakana}\\p{Hangul}])", " $1 ")
  t <- stri_split_regex(stri_trim_both(s), "\\s+")[[1]]
  t <- t[t != "" & !(t %in% fillers)]
  # Letters spelled one by one (G P A) are one word (gpa).
  out <- character(0)
  run <- character(0)
  for (w in c(t, "")) {
    if (stri_detect_regex(w, "^[a-z]$")) {
      run <- c(run, w)
    } else {
      if (length(run)) out <- c(out, paste(run, collapse = ""))
      run <- character(0)
      if (w != "") out <- c(out, w)
    }
  }
  out
}
# Token sequences as strings of one character a token, for adist.
edits <- function(ref, hyp) {
  vocab <- unique(c(ref, hyp))
  code <- function(x) intToUtf8(0xE000 + match(x, vocab))
  if (!length(ref)) return(length(hyp))
  if (!length(hyp)) return(length(ref))
  drop(adist(code(ref), code(hyp)))
}
latin <- function(t) t[stri_detect_regex(t, "^[a-z0-9']+$")]

results <- list()
for (key in keys) {
  r <- read.delim(run(key), header = FALSE, quote = "", col.names = c("wav", "seconds", "took", "hyp"), colClasses = c("character", "numeric", "numeric", "character"), encoding = "UTF-8")
  r$hyp[is.na(r$hyp)] <- ""
  m <- merge(manifest, r, by = "wav")
  m$key <- key
  m$ref_tokens <- 0
  m$errors <- 0
  m$en_ref <- 0
  m$en_kept <- 0
  m$traditional <- FALSE
  han_ref <- stri_detect_regex(m$ref, "\\p{Han}")
  han_hyp <- stri_detect_regex(m$hyp, "\\p{Han}")
  m$wrong_script <- m$set %in% c("mixed", "zh-c", "en-c") & han_ref != han_hyp
  m$ascii_punct <- stri_detect_regex(m$hyp, "\\p{Han}[,.?!:;]")
  for (i in seq_len(nrow(m))) {
    rt <- tokens(m$ref[i])
    ht <- tokens(m$hyp[i])
    m$ref_tokens[i] <- length(rt)
    m$errors[i] <- edits(rt, ht)
    re <- latin(rt)
    m$en_ref[i] <- length(re)
    m$en_kept[i] <- sum(re %in% latin(ht))
    m$traditional[i] <- stri_trans_general(m$hyp[i], "Traditional-Simplified") != m$hyp[i]
  }
  results[[key]] <- m
}
all <- do.call(rbind, results)
write.table(all[, c("key", "set", "id", "duration", "took", "errors", "ref_tokens", "ref", "hyp")], file.path(work, "results", "all.tsv"), sep = "\t", quote = FALSE, row.names = FALSE)

sets <- c("mixed", "zh-c", "en-c", "en", "zh", "ja")
summary <- do.call(rbind, lapply(keys, function(k) {
  m <- all[all$key == k, ]
  rate <- sapply(sets, function(s) with(m[m$set == s, ], 100 * sum(errors) / sum(ref_tokens)))
  short <- m$set %in% c("mixed", "zh-c", "en-c") & m$duration < 3
  data.frame(
    model = k,
    t(round(rate, 1)),
    mixed_short = round(with(m[short & m$set == "mixed", ], 100 * sum(errors) / sum(ref_tokens)), 1),
    english_kept = round(with(m[m$set == "mixed", ], 100 * sum(en_kept) / sum(en_ref)), 1),
    traditional = sum(m$traditional & m$set %in% c("mixed", "zh-c", "zh")),
    wrong_script = sum(m$wrong_script),
    ascii_punct = sum(m$ascii_punct & m$set %in% c("mixed", "zh-c", "zh")),
    empty = sum(m$hyp == "" & m$ref_tokens > 0),
    ms_per_clip = round(1000 * median(m$took)),
    x_realtime = round(sum(m$duration) / sum(m$took), 1),
    check.names = FALSE
  )
}))
names(summary)[2:7] <- sets
write.csv(summary, file.path(work, "results", "summary.csv"), row.names = FALSE)
cat(sprintf("\nClips: %s\n", paste(sprintf("%s %d", sets, sapply(sets, function(s) sum(manifest$set == s))), collapse = ", ")))
cat("Error rates in percent, lower is better. mixed_short: mixed clips under 3 s. english_kept: share of the English words in mixed clips written as said.\n")
cat("traditional: Mandarin clips written in traditional characters. wrong_script: ASCEND clips written in Chinese characters where none were said, or with none where some were.\n")
cat("ascii_punct: Mandarin clips with ASCII punctuation after a Chinese character. empty: clips with speech written as nothing.\n\n")
print(summary, row.names = FALSE)
