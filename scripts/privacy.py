"""Check Git snapshots without logging private values. Python 3.9+."""
import hashlib
import re
import subprocess
import sys


def git(*args):
    return subprocess.check_output(["git", *args])


RULES = {
    "personal email": rb"(?i)\b[\w.+-]+@(?![a-z0-9]+\.dll\b)(?![\w.-]*noreply\.github\.com\b|[\w.-]*\.invalid\b)[\w.-]+\.[a-z]{2,}\b",
    "user profile": rb"(?i)(?:[a-z]:[/\\]+users|/home|/users)[/\\]+[\w.-]+",
    "Windows identity": rb"(?i)S-1-5-21-\d{4,}-\d+-\d+-\d+",
    "private IPv4": rb"(?<![\w.])(?:10\.\d+|192\.168|172\.(?:1[6-9]|2\d|3[01])|169\.254)\.\d{1,3}\.\d{1,3}\b",
    "hardware address": rb"(?i)\b(?:[a-f0-9]{2}[:-]){5}[a-f0-9]{2}\b",
    "account number": rb"(?i)\b[a-z]\d{8,12}\b|(?<![\w.])\d{10,12}(?![\w.])",
    "secret": rb"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----|gh[pousr]_[\w]{35,}|github_pat_[\w]{40,}|AKIA[A-Z0-9]{16}",
    "credential": rb"""(?i)["']?(?:password|passwd|api_key|access_token|secret)["']?\s*[:=]\s*["'][^"'\r\n]{6,}["']""",
}
PRIVATE = re.compile(rb"(?i)(?:^|/)(?:\.env[^/]*|credentials[^/]*|settings\.json|id_rsa|id_ed25519|[^/]+\.(?:log|pcapng?|dmp|pdb|key|pem|pfx|exe|zip|png|jpe?g)|RuijieConnect-[^/]+\.txt)$")
ANON = re.compile(rb"^[^@\s]+@users\.noreply\.github\.com$")
failures = set()


# Exact reviewed literals only: upstream credits, protocol constants and test fixtures.
REVIEWED = {
    "5c08ebd9b91e76f94a80653cec67c9f86fea91646ce5a444f3517b16fe46f682",  # update.rs / personal email
    "f7b11509f4d675c3c44f0dd37ca830bb02e8cfa58f04c46283c4bfcbdce1ff45",  # lib.rs / account number
    "c2f9dc84f83e025c8ab43be44532ca6db1cc13e4e3371d666a3f6ad3b67ab33e",  # storage.rs / credential
    "6dda5fcddc7bc764174f12962cb80fe3753adb22c450e73f75d64ac518d90624",  # mod.rs / private IPv4
    "091374be4bd5f787be39d02390972c5a57d8f08818c42b4328f486f3e1b8e2f9",  # report.rs / hardware address
    "c7f0af47503c6b4836bacb4ea15f8c71afc97c48a0039a886ead23278afe3821",  # ChineseSimplified.isl / personal email
    "e39935158a4c2463b2babef8bce3ce580d0013362347f131c2554d2346e58bbc",  # ChineseSimplified.isl / personal email
    "54c6dfad4553b837c5e5b2080714cfb7cbae24089f2c52037db49c96f95d3b5c",  # rjwhirlpool_sbox.c / personal email
    "2ac066052750cef6697d2082070f09dcef7f17627ec728a6f9e75f1fe1d37d6e",  # capture.c / hardware address
    "3bf8151aad3c3d525f6edbc0e0228d398776d0186b2662f229c2242c9dc3e896",  # windows_frames.c / credential
    "616e4c2713583760bd431da9ad781e04d6c3ed828dbc29fde78b6b63099c4557",  # daemon.ps1 / credential
}


def scan(data, label):
    if b"\0" in data:
        failures.add((label, "binary file"))
    for reason, pattern in RULES.items():
        if any(hashlib.sha256(m.group()).hexdigest() not in REVIEWED
               for m in re.finditer(pattern, data)):
            failures.add((label, reason))


def check_tree(tree):
    entries = git("ls-tree", "-rz", tree).split(b"\0")
    proc = subprocess.Popen(["git", "cat-file", "--batch"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    for entry in filter(None, entries):
        meta, path = entry.split(b"\t", 1)
        oid = meta.split()[2]
        label = oid[:10].decode()
        if PRIVATE.search(path):
            failures.add((label, "private or binary filename"))
        scan(path, label)
        proc.stdin.write(oid + b"\n")
        proc.stdin.flush()
        _, kind, size = proc.stdout.readline().split()
        data = proc.stdout.read(int(size))
        proc.stdout.read(1)
        if kind != b"blob":
            raise ValueError("unexpected object")
        scan(data, label)
    proc.stdin.close()
    if proc.wait():
        raise RuntimeError("git cat-file failed")


def identity(email):
    if not ANON.fullmatch(email):
        failures.add(("identity", "use GitHub users.noreply.github.com"))


if __name__ == "__main__":
    mode = sys.argv[1]
    if mode == "index":
        for role in ("AUTHOR", "COMMITTER"):
            identity(git("var", "GIT_" + role + "_IDENT").split(b"<")[-1].split(b">")[0])
        check_tree(git("write-tree").strip().decode())
    elif mode == "message":
        from pathlib import Path
        scan(Path(sys.argv[2]).read_bytes(), "message")
    elif mode == "ci":
        check_tree("HEAD")
        for rev in git("rev-list", "HEAD").splitlines():
            author, committer, message = git("show", "-s", "--format=%ae%x00%ce%x00%B", rev.decode()).split(b"\0", 2)
            identity(author)
            identity(committer)
            scan(message, rev[:10].decode())
    else:
        raise SystemExit("expected index, message or ci")
    for label, reason in sorted(failures):
        print("Privacy check:", label, reason)
    sys.exit(bool(failures))
