"""Verify the pinned Hub inference subset against its recorded inventory."""

import hashlib
import json
from pathlib import Path
import sys


def main():
    inventory = json.loads(Path(sys.argv[1]).read_text())
    root = Path(sys.argv[2])
    if root.name != inventory["sha"]:
        raise SystemExit("Snapshot does not match the recorded revision")
    directories = {"scheduler", "text_encoder", "tokenizer", "transformer", "vae"}
    files = []
    for entry in inventory["siblings"]:
        filename = entry["rfilename"]
        if filename != "model_index.json" and filename.split("/")[0] not in directories:
            continue
        path = root / filename
        if path.stat().st_size != entry["size"]:
            raise SystemExit(f"Size mismatch for {filename}")
        expected = entry.get("lfs", {}).get("sha256")
        with path.open("rb") as stream:
            if expected is not None:
                digest = hashlib.file_digest(stream, "sha256").hexdigest()
            else:
                blob = hashlib.sha1(f"blob {entry['size']}\0".encode())
                blob.update(stream.read())
                digest, expected = blob.hexdigest(), entry["blobId"]
        if digest != expected:
            raise SystemExit(f"Content digest mismatch for {filename}")
        files.append({"file": filename, "bytes": entry["size"], "digest": digest})
    print(json.dumps({"repository": inventory["id"], "revision": root.name, "files": files},
                     indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
