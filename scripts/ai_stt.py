#!/usr/bin/env python3
"""Optional local faster-whisper speech-to-text bridge for GTA 5 Online TR.
Runs strictly on CPU (0 VRAM) using int8 quantization; receives short WAV chunks
captured via Windows WASAPI Loopback and emits JSON transcription lines.
"""
import json
import os
import sys
import time


def emit(obj):
    sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def main():
    try:
        from faster_whisper import WhisperModel
    except Exception:
        emit({"ready": False, "error": "faster-whisper kurulu degil (pip install faster-whisper)"})
        return

    loaded_name = None
    model = None
    emit({"ready": True})

    for raw in sys.stdin:
        line = raw.strip()
        if not line:
            continue
        if line == "EXIT":
            break
        try:
            req = json.loads(line)
            wav_path = str(req.get("wav", "")).strip()
            model_name = str(req.get("model", "base.en")).strip() or "base.en"
            lang = str(req.get("language", "en")).strip() or None
            if not wav_path or not os.path.isfile(wav_path):
                emit({"ok": False, "error": "wav missing"})
                continue

            if model is None or loaded_name != model_name:
                threads = max(2, min(4, (os.cpu_count() or 4) // 2))
                model = WhisperModel(
                    model_name,
                    device="cpu",
                    compute_type="int8",
                    cpu_threads=threads,
                )
                loaded_name = model_name

            t0 = time.perf_counter()
            segments, _ = model.transcribe(
                wav_path,
                language=lang,
                beam_size=1,
                vad_filter=True,
                condition_on_previous_text=False,
            )
            text = " ".join(seg.text.strip() for seg in segments if seg.text.strip()).strip()
            ms = int((time.perf_counter() - t0) * 1000)
            if text:
                emit({"ok": True, "text": text, "ms": ms})
            else:
                emit({"ok": False, "text": "", "ms": ms})
        except Exception as exc:
            emit({"ok": False, "error": str(exc)[:180]})


if __name__ == "__main__":
    main()
