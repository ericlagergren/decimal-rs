"""Make a fixed corpus of canonical signed inputs and independent expected results."""
from fractions import Fraction as F
from math import gcd
from random import Random
import sys
sys.set_int_max_str_digits(0)
r = Random(917203)
def word(k):
    return (1 << (k-1)) | r.getrandbits(k-1)
def val(k,den=None):
    while True:
        a,b=word(k),den or word(k)
        if gcd(a,b)==1: return F(r.choice([-a,a]),b)
def write(kind,k,x,y):
    print(kind,k,x,y,x+y,x-y,x*y,x/y,sep='\t')
for k in [14,30,60,120,256,1024,4096]:
    for _ in range(32):
        write('independent',k,val(k),val(k))
for k in [60,120,1024,4096]:
    for _ in range(32):
        x = val(k)
        write('common',k,x,val(k,x.denominator))
        write('inverse',k,x,1/x)
        write('identical',k,x,x)
# Append new widths to preserve the existing 65536-bit input stream.
for k in [256, 1024, 4096, 16384, 65536, 32768]:
    for _ in range(32):
        a,b = word(k),word(k)
        print('gcd',k,a,b,gcd(a,b),sep='\t')

# Replay the independent 256-bit inputs from the Intel comparison.
# Consume the smaller widths in the original order for each seed.
for seed in range(1, 11):
    r = Random(seed)
    for k in [14, 30, 60, 120, 256]:
        for _ in range(32):
            x, y = val(k), val(k)
            if k == 256:
                write(f'independent-seed-{seed:02}', k, x, y)
