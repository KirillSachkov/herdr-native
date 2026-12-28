"""Read the actual GNOME screen reader's speech stream on a private X display."""
from contextlib import contextmanager, ExitStack
import os
from pathlib import Path
import re
import subprocess as sp
import tempfile
from xml.etree import ElementTree


def stop(child):
    if child.poll() is None:
        child.terminate()
        try:
            child.wait(5)
        except sp.TimeoutExpired:
            child.kill()
            child.wait()


@contextmanager
def listen(until):
    if (not Path("/.dockerenv").exists() or os.environ.get("DISPLAY") != ":93"
            or os.environ.get("XDG_RUNTIME_DIR") != "/tmp/session"):
        raise RuntimeError("Run in the private test container")
    with tempfile.TemporaryDirectory(prefix="reader-") as tmp, ExitStack() as tasks:
        root = Path(tmp)
        env = dict(os.environ, HOME=tmp, XDG_CONFIG_HOME=tmp)
        conf = root / "speech-dispatcher"
        conf.mkdir()
        log = root / "speech.log"
        (conf / "speechd.conf").write_text(
            f'LogLevel 4\nCustomLogFile "protocol" "{log}"\n'
            'AudioOutputMethod "alsa"\nAudioALSADevice "null"\n'
            'AddModule "dummy" "sd_dummy" ""\nDefaultModule dummy\n')
        err = tasks.enter_context((root / "output").open("w"))

        def start(*args):
            child = sp.Popen(args, env=env, stdin=sp.DEVNULL, stdout=err, stderr=err)
            tasks.callback(stop, child)
            return child

        speech = start("speech-dispatcher", "-s")
        until("speech dispatcher", Path("/tmp/session/speech-dispatcher/speechd.sock").exists, 5)
        reader = start("orca", "-e", "speech", "-d", "braille")
        cursor = 0

        def messages():
            if log.exists():
                for xml in re.findall(r"<speak>.*?</speak>", log.read_text(errors="replace")):
                    yield "".join(ElementTree.fromstring(xml).itertext()).rstrip(".")

        def hear(label):
            # The dispatcher receives SSML. Require complete announcements
            # in order, never borrowing one from the preceding appearance.
            def heard():
                nonlocal cursor
                if reader.poll() is not None or speech.poll() is not None:
                    raise RuntimeError("Screen reader exited")
                for index, words in enumerate(messages()):
                    if index >= cursor and words == label:
                        cursor = index + 1
                        print("Orca spoke", words)
                        return True
                return False

            until("Orca speech for " + label, heard, 8)

        try:
            hear("Screen reader on")
            yield hear
        except BaseException:
            print("Speech dispatcher received", list(messages()))
            print((root / "output").read_text(errors="replace")[-1200:])
            raise
