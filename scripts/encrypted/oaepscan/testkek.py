"""testkek.py CANDIDATES.txt IEKINFO SINF BIN -- try every scanner candidate as the session key."""
import os, sys, importlib.util
spec = importlib.util.spec_from_file_location(
    "ipgdec", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "ipgdec.py"))
ipg = importlib.util.module_from_spec(spec); spec.loader.exec_module(ipg)

cands = set()
for line in open(sys.argv[1]):
    if "msg=" not in line:
        continue
    m = bytes.fromhex(line.split("msg=")[1].strip())
    for o in range(0, len(m) - 15):
        cands.add(m[o:o + 16])
ik, sf, bn = (open(p, "rb").read() for p in sys.argv[2:5])
print(len(cands), "candidate keys")
for k in cands:
    out, why = ipg.decrypt(ik, sf, bn[:4096], kek=k)
    if out is not None:
        print("KEK FOUND", k.hex(), why)
        break
else:
    print("no candidate works")
