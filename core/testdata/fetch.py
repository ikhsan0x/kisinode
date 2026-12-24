#!/usr/bin/env python3
"""Regenerates the test vectors in this directory from their official sources.

The sources are pinned by commit. Only ML-DSA-44 with a context string and
without pre-hashing is kept, because that is the only variant Kisinode uses.
"""

import json
import urllib.request
from pathlib import Path

HERE = Path(__file__).parent
ACVP = (
    "https://raw.githubusercontent.com/usnistgov/ACVP-Server/"
    "3adf0837732eab0f801b387692b2db2166687208/gen-val/json-files/ML-DSA-{}-FIPS204/internalProjection.json"
)
WYCHEPROOF = (
    "https://raw.githubusercontent.com/C2SP/wycheproof/"
    "cb2308fa39a7451e03405ef4796d62dc9924d82d/testvectors_v1/{}.json"
)


def fetch(url):
    with urllib.request.urlopen(url) as response:
        return response.read()


def acvp(kind, fields):
    tests = []
    for group in json.loads(fetch(ACVP.format(kind)))["testGroups"]:
        pure = kind == "keyGen" or (
            group["signatureInterface"] == "external" and group["preHash"] == "pure"
        )
        if group["parameterSet"] == "ML-DSA-44" and pure:
            tests += [{f: test[f] for f in fields if f in test} for test in group["tests"]]
    return tests


vectors = {
    "keyGen": acvp("keyGen", ["tcId", "seed", "pk"]),
    "sigGen": acvp("sigGen", ["tcId", "sk", "message", "context", "rnd", "signature"]),
    "sigVer": acvp("sigVer", ["tcId", "pk", "message", "context", "signature", "testPassed", "reason"]),
}
(HERE / "acvp-ml-dsa-44.json").write_text(json.dumps(vectors, indent=1) + "\n")
for name in ["mldsa_44_verify_test", "mldsa_44_sign_seed_test"]:
    (HERE / f"wycheproof-{name}.json").write_bytes(fetch(WYCHEPROOF.format(name)))
