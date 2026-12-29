"""Exercise only TDLib's synchronous text parser, without creating a client."""

import ctypes
import json
from pathlib import Path


def main():
    library = Path(__file__).resolve().parent / ".cache/build-1.8.72/libtdjson.dylib"
    execute = ctypes.CDLL(str(library)).td_execute
    execute.argtypes = [ctypes.c_char_p]
    execute.restype = ctypes.c_char_p
    request = {"@type": "getTextEntities", "text": "Hello #layang"}
    raw = execute(json.dumps(request).encode("utf-8"))
    if not raw:
        raise SystemExit("td_execute returned no result")
    expected = {
        "@type": "textEntities",
        "entities": [
            {"@type": "textEntity", "offset": 6, "length": 7,
             "type": {"@type": "textEntityTypeHashtag"}}
        ],
    }
    if json.loads(raw) != expected:
        raise SystemExit("Unexpected getTextEntities result")
    print(f"PASS: getTextEntities ({library.name})")


if __name__ == "__main__":
    main()
