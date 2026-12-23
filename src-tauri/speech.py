# Turns a recording into text on this computer, with faster-whisper (see src/speech.rs, which
# chooses the model and where it runs). Prints one JSON object per line.
#   python -I speech.py fetch <model>
#   python -I speech.py <audio> <model> <cuda|cpu> <language> <names the recording may mention>
# With "-" as <audio>, its path comes in a line of stdin once the model is loaded.
import glob
import json
import os
import sys


def say(**what):
    print(json.dumps(what), flush=True)


# Text that compresses more than this is the same words over and over (Whisper's own limit).
STUCK = 2.4

# NVIDIA's libraries installed with pip are not where Windows looks for them.
for base in sys.path:
    for d in glob.glob(os.path.join(base, "nvidia", "*", "bin")):
        os.add_dll_directory(d)
        os.environ["PATH"] = d + os.pathsep + os.environ["PATH"]

from faster_whisper import BatchedInferencePipeline, WhisperModel, decode_audio, download_model  # noqa: E402

if sys.argv[1] == "fetch":
    download_model(sys.argv[2])
    say(done=True)
    sys.exit()

path, name, device, lang, names = sys.argv[1:6]
audio = None if path == "-" else decode_audio(path)


def again(model, s):
    """A piece where the model got stuck on the same words: heard again on its own, trying other
    ways until it stops repeating itself. The batches above only try once."""
    piece = audio[int(s.start * 16000) : int(s.end * 16000)]
    parts, _ = model.transcribe(piece, language=lang, beam_size=5, vad_filter=True, condition_on_previous_text=False)
    return " ".join(p.text.strip() for p in parts if p.compression_ratio <= STUCK)


def run(gpu):
    global audio
    if gpu:
        model = WhisperModel(name, device="cuda", compute_type="int8_float16")
    else:
        model = WhisperModel(name, device="cpu", compute_type="int8", cpu_threads=max(4, (os.cpu_count() or 8) * 6 // 10))
    if audio is None:
        given = sys.stdin.buffer.readline().decode("utf-8").strip()
        if not given:  # there was nothing to listen to, or the app was closed
            sys.exit()
        audio = decode_audio(given)
    say(ready=True)
    segments, info = BatchedInferencePipeline(model).transcribe(
        audio, language=lang, batch_size=8 if gpu else 4, beam_size=5 if gpu else 1, hotwords=names or None
    )
    say(duration=info.duration, gpu=gpu)
    for s in segments:
        text = again(model, s) if s.compression_ratio > STUCK else s.text.strip()
        say(start=s.start, end=s.end, text=text)


try:
    run(device == "cuda")
except RuntimeError as e:
    # Out of the card's memory, or a driver that does not match: the processor can always do it.
    if device != "cuda":
        raise
    say(warning=str(e))
    run(False)
say(done=True)
