"""Independent end-to-end comparison with Python integer divmod."""
import json
import random
import subprocess

B = 10**19
rng = random.Random(0x7A5D4)
def pack(n):
    words = []
    while n:
        n, word = divmod(n, B)
        words.append(str(word))
    return ','.join(words) or '0'

def unpack(words):
    n = 0
    for word in reversed(words):
        assert 0 <= word < B
        n = n * B + word
    return n

def cases():
    for i in range(25000):
        m = rng.choice([1, 1, 2, 3, 4, 8, 16, 32, 64])
        n = rng.choice([1, 2, 3, 5, 10, 17, 65])
        d = rng.randrange(B**(m-1), B**m)
        if i%2 == 0:
            d = rng.choice([1, 2, 9, B//2, B-1])*B**(m-1) + rng.randrange(B**(m-1))
        q = rng.choice([0, 1, B**n-1, B**n, rng.randrange(B**n)])
        r = rng.choice([0, 1%d, d-1, rng.randrange(d)])
        yield q*d+r, d
    for m in (128,256,512,513,1024,1025,2049):
        for _ in range(4):
            yield rng.randrange(B**(2*m)), rng.randrange(B**(m-1), B**m)

subprocess.run(['cargo','build','--release','--offline','--example','oracle'],check=True)
samples = list(cases())
for start in range(0,len(samples),250):
    batch = samples[start:start+250]
    lines = ''.join(f'{pack(a)} {pack(b)}\n' for a,b in batch)
    result = subprocess.run(['target/release/examples/oracle'],input=lines,
                            text=True,check=True,capture_output=True)
    for j,((a,b),row) in enumerate(zip(batch,result.stdout.splitlines(),strict=True)):
        q,r = map(unpack,json.loads(row))
        assert (q,r) == divmod(a,b), start+j
print(f'Python divmod matched {len(samples)} pairs.')
