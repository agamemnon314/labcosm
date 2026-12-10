"""Prove the sustained-production gate accepts real work and rejects a stalled driver."""
import subprocess
import sys

args = ["cargo", "run", "--locked", "--release", "-p", "sim-core", "--example", "facility_stress_bench"]
subprocess.run(args, check=True)
stalled = subprocess.run([*args, "--", "--legacy-unload"], text=True,
                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
if stalled.returncode == 0 or not all(x in stalled.stdout for x in ("WrongProcess", "turnover gate at 1000")):
    sys.exit("stalled-driver control failed for the wrong reason:\n" + stalled.stdout)
print("Stalled-driver control detected WrongProcess and failed the turnover gate.")
