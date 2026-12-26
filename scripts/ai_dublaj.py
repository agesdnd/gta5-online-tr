import asyncio
import hashlib
import json
import os
import re
import sys
import tempfile
import time
import wave

# Oyunu kastırmamak için ONNX/CPU thread sınırı (0% GPU / 0 MB VRAM)
os.environ.setdefault("OMP_NUM_THREADS", "2")
os.environ.setdefault("OPENBLAS_NUM_THREADS", "2")
os.environ.setdefault("MKL_NUM_THREADS", "2")

try:
    import edge_tts
    HAS_EDGE = True
except Exception:
    HAS_EDGE = False

try:
    from piper_tts import PiperVoice
    from piper_tts.config import SynthesisConfig
    HAS_PIPER = True
except Exception:
    HAS_PIPER = False

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
PIPER_DIR = os.path.join(SCRIPT_DIR, "piper_models")
PRONUNCIATION_PATH = os.path.join(SCRIPT_DIR, "telaffuz.json")
CACHE_DIR = os.path.join(tempfile.gettempdir(), "gta5_ai_dublaj_cache")
os.makedirs(CACHE_DIR, exist_ok=True)

_pronunciation_rules: list[tuple[re.Pattern, str]] = []
_pronunciation_mtime: float = 0.0


def load_pronunciation_rules() -> list[tuple[re.Pattern, str]]:
    global _pronunciation_rules, _pronunciation_mtime
    if not os.path.exists(PRONUNCIATION_PATH):
        return []
    try:
        mtime = os.path.getmtime(PRONUNCIATION_PATH)
        if mtime == _pronunciation_mtime and _pronunciation_rules:
            return _pronunciation_rules
        with open(PRONUNCIATION_PATH, "r", encoding="utf-8-sig") as f:
            data = json.load(f)
        if isinstance(data, dict):
            items = sorted(
                [(k.strip(), str(v).strip()) for k, v in data.items() if k and v],
                key=lambda kv: len(kv[0]),
                reverse=True,
            )
            _pronunciation_rules = [
                (re.compile(r"\b" + re.escape(k) + r"\b", re.IGNORECASE), v)
                for k, v in items
            ]
            _pronunciation_mtime = mtime
    except Exception:
        pass
    return _pronunciation_rules


def apply_turkish_phonetics(text: str) -> str:
    work = text
    for pat, repl in load_pronunciation_rules():
        work = pat.sub(lambda _, r=repl: r, work)
    return work

FEMALE_SPEAKERS = {
    "paige", "agatha", "ms. baker", "baker", "wendy", "tracey", "amanda",
    "jodi", "sessanta", "imani", "bryony", "mimi", "lupe", "assistant",
    "molly", "tanisha", "maude", "denise", "patricia", "karen"
}

_piper_voices: dict[str, object] = {}


def list_piper_models() -> list[str]:
    if not os.path.isdir(PIPER_DIR):
        return []
    models = []
    for fname in sorted(os.listdir(PIPER_DIR)):
        if fname.endswith(".onnx") and os.path.exists(os.path.join(PIPER_DIR, fname + ".json")):
            models.append(os.path.splitext(fname)[0])
    return models


def get_piper_voice(preferred_model: str = ""):
    if not HAS_PIPER:
        return None, ""
    available = list_piper_models()
    if not available:
        return None, ""

    chosen = preferred_model if preferred_model in available else available[0]
    if chosen not in _piper_voices:
        # Bellek tasarrufu: en fazla 2 yerel model bellekte tutulsun
        if len(_piper_voices) >= 2:
            oldest = next(iter(_piper_voices))
            del _piper_voices[oldest]
        model_path = os.path.join(PIPER_DIR, chosen + ".onnx")
        _piper_voices[chosen] = PiperVoice.load(model_path, use_cuda=False)
    return _piper_voices[chosen], chosen


def split_speaker(text: str) -> tuple[str, str]:
    clean_text = text.strip()
    m = re.match(r"^([A-Za-zÇĞİÖŞÜçğıöşü0-9\.\s]{2,24})(?:\s*\([^)]+\))?\s*:\s*(.+)$", clean_text, re.DOTALL)
    if m:
        return m.group(1).strip().lower(), m.group(2).strip()
    return "", clean_text


def pick_edge_voice(text: str, preferred_gender: str = "auto") -> tuple[str, str]:
    speaker, body = split_speaker(text)
    if preferred_gender == "female":
        return "tr-TR-EmelNeural", body
    if preferred_gender == "male":
        return "tr-TR-AhmetNeural", body
    if speaker and speaker in FEMALE_SPEAKERS:
        return "tr-TR-EmelNeural", body
    return "tr-TR-AhmetNeural", body


def synthesize_piper(text: str, preferred_model: str = "", length_scale: float = 0.92) -> tuple[str, str]:
    voice, model_name = get_piper_voice(preferred_model)
    if voice is None:
        raise RuntimeError("piper_model_unavailable")
    _, spoken = split_speaker(text)
    if not spoken:
        spoken = text.strip()
    spoken = apply_turkish_phonetics(spoken)

    key = hashlib.md5(f"piper|{model_name}|{length_scale}|{spoken}".encode("utf-8")).hexdigest()
    out_path = os.path.join(CACHE_DIR, f"{key}.wav")
    if os.path.exists(out_path) and os.path.getsize(out_path) > 256:
        try:
            os.utime(out_path, None)
        except Exception:
            pass
        return out_path, f"Piper {model_name} (Yerel CPU)"

    tmp_path = f"{out_path}.{os.getpid()}.tmp"
    try:
        syn_cfg = SynthesisConfig(length_scale=length_scale)
        with wave.open(tmp_path, "wb") as wf:
            voice.synthesize_wav(spoken, wf, syn_config=syn_cfg)
        os.replace(tmp_path, out_path)
    except Exception:
        try:
            if os.path.exists(tmp_path):
                os.remove(tmp_path)
        except Exception:
            pass
        raise
    return out_path, f"Piper {model_name} (Yerel CPU)"


async def synthesize_edge(text: str, gender: str = "auto", rate: str = "+8%") -> tuple[str, str]:
    if not HAS_EDGE:
        raise RuntimeError("edge_tts_unavailable")
    voice, spoken = pick_edge_voice(text, gender)
    spoken = apply_turkish_phonetics(spoken)
    key = hashlib.md5(f"edge|{voice}|{rate}|{spoken}".encode("utf-8")).hexdigest()
    out_path = os.path.join(CACHE_DIR, f"{key}.mp3")
    if os.path.exists(out_path) and os.path.getsize(out_path) > 512:
        try:
            os.utime(out_path, None)
        except Exception:
            pass
        return out_path, f"Edge {voice}"

    tmp_path = f"{out_path}.{os.getpid()}.tmp"
    try:
        comm = edge_tts.Communicate(text=spoken, voice=voice, rate=rate)
        await comm.save(tmp_path)
        os.replace(tmp_path, out_path)
    except Exception:
        try:
            if os.path.exists(tmp_path):
                os.remove(tmp_path)
        except Exception:
            pass
        raise
    return out_path, f"Edge {voice}"


def cleanup_cache(max_files: int = 100):
    try:
        now = time.time()
        files = []
        for f in os.listdir(CACHE_DIR):
            p = os.path.join(CACHE_DIR, f)
            if f.endswith(".tmp"):
                try:
                    if now - os.path.getmtime(p) > 60:
                        os.remove(p)
                except Exception:
                    pass
            elif f.endswith(".mp3") or f.endswith(".wav"):
                files.append(p)
        if len(files) > max_files:
            files.sort(key=lambda p: os.path.getmtime(p))
            for old in files[: len(files) - max_files]:
                try:
                    os.remove(old)
                except Exception:
                    pass
    except Exception:
        pass


async def main():
    models = list_piper_models()
    sys.stdout.write(json.dumps({"ready": True, "piper": HAS_PIPER and len(models) > 0, "models": models, "edge": HAS_EDGE}) + "\n")
    sys.stdout.flush()

    loop = asyncio.get_running_loop()
    while True:
        line = await loop.run_in_executor(None, sys.stdin.readline)
        if not line:
            break
        line = line.strip()
        if not line:
            continue
        if line == "EXIT":
            break

        t0 = time.perf_counter()
        try:
            req = json.loads(line)
            if not isinstance(req, dict):
                sys.stdout.write(json.dumps({"ok": False, "error": "invalid_request"}) + "\n")
                sys.stdout.flush()
                continue
            text = (req.get("text") or "").strip()
            engine = (req.get("engine") or "piper").lower()
            piper_model = (req.get("piper_model") or "").strip()
            gender = req.get("gender") or "auto"
            rate = req.get("rate") or "+8%"
            if not text:
                sys.stdout.write(json.dumps({"ok": False, "error": "empty"}) + "\n")
                sys.stdout.flush()
                continue

            path = None
            voice_used = ""

            if engine == "piper":
                try:
                    path, voice_used = await loop.run_in_executor(None, synthesize_piper, text, piper_model, 0.92)
                except Exception:
                    if HAS_EDGE:
                        path, voice_used = await asyncio.wait_for(synthesize_edge(text, gender, rate), timeout=6.0)
                    else:
                        raise
            else:
                try:
                    path, voice_used = await asyncio.wait_for(synthesize_edge(text, gender, rate), timeout=5.5)
                except Exception:
                    path, voice_used = await loop.run_in_executor(None, synthesize_piper, text, piper_model, 0.92)

            cleanup_cache()
            ms = int((time.perf_counter() - t0) * 1000)
            sys.stdout.write(json.dumps({"ok": True, "path": path, "voice": voice_used, "ms": ms}) + "\n")
            sys.stdout.flush()
        except Exception as ex:
            sys.stdout.write(json.dumps({"ok": False, "error": str(ex)[:120]}) + "\n")
            sys.stdout.flush()


if __name__ == "__main__":
    if sys.platform == "win32":
        sys.stdin.reconfigure(encoding="utf-8", errors="replace")
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    asyncio.run(main())
