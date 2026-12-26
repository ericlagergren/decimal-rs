"""Unbounded arithmetic contracts for large coefficient multiplication.
Run from the crate root with Python and z3-solver installed.
"""
import math
import re
from pathlib import Path
import z3 as z

B = 2**64
W = 2**64
count = 0

def prove(name, assumptions, result, logic='QF_NRA'):
    global count
    s = z.SolverFor(logic)
    s.set(timeout=12000)
    s.add(*assumptions)
    if s.check() != z.sat:
        raise RuntimeError(name + ": false or undecided assumptions")
    s.add(z.Not(result))
    verdict = s.check()
    if verdict != z.unsat:
        raise RuntimeError(name + ": " + str(s.model() if verdict == z.sat else s.reason_unknown()))
    print("PASS", name, flush=True)
    count += 1

def check(ok):
    if not ok:
        raise RuntimeError('invalid arithmetic certificate')

def digit(x, radix):
    return z.And(x>=0, x<=radix-1)

# The three pieces are smaller than T = B^ceil(n/3).
a,b,c,d,e,f,T = z.Reals("a b c d e f T")
A=lambda t:a+t*(b+t*c)
D=lambda t:d+t*(e+t*f)
F=lambda t:A(t)*D(t)
p=[T>=2]+[digit(x,T) for x in (a,b,c,d,e,f)]
lo=a*d
hi=c*f
even=F(1)+F(-1)
mid=even/2-lo-hi
odd=F(1)-even/2
triple=(F(2)-lo-16*hi)/2-2*mid-odd
one=odd-triple/3
prove("Toom evaluations fit h+1 limbs",p,z.And(A(2)<7*T,A(-1)>-T,A(-1)<2*T))
prove("Toom sign handling and 2h+2 capacity",p,
      z.And(F(1)>=F(-1),F(1)>=-F(-1),F(2)<49*T*T,even<18*T*T))
prove("Toom first exact half",p,even==2*(lo+a*f+b*e+c*d+hi))
prove("Toom second exact half",p,F(2)-lo-16*hi==2*(a*e+b*d+2*mid+4*(b*f+c*e)))
prove("Toom exact third and nonnegative coefficients",p,
      z.And(triple==3*(b*f+c*e),mid==a*f+b*e+c*d,one==a*e+b*d,mid>=0,one>=0,triple>=0))
prove("Toom recomposition",p,F(T)==lo+one*T+mid*T*T+(triple/3)*T**3+hi*T**4)
x,r=z.Ints("word rem")
for divisor in (2,3):
    t=r*B+x
    prove(f"binary short division by {divisor}", [digit(x,B),digit(r,divisor)],
          z.And(t<B*B, t/divisor<B, t==(t/divisor)*divisor+t%divisor), "QF_LIA")
n,h=z.Ints("n h")
prove("Toom recursive workspace and offsets",[n>=12,h==(n+2)/3],
      z.And(16*(h+1)<=8*n,h+1<n,4*h+2<=2*n,0<n-2*h,n-2*h<=h),"QF_LIA")

prove("extended product includes both overhangs once",[],
      (a+b*T)*(c+d*T)==a*c+T*a*d+T*b*(c+d*T))
prove("extended row carry fits a limb",[digit(a,B),digit(b,B),digit(c,B),digit(d,B)],
      a*b+c+d<B*B)
# Lucas certificates for the actual moduli. Complete factorization of p-1,
# trial primality for every small factor, exact modular powers and GCDs.
source=Path("crates/numkit/src/coeff/ntt.rs").read_text()
P,Q,R=[int(x.replace('_','')) for x in re.findall(r'const [PQR]: u64 = ([0-9_]+);',source)]
check(0<P<Q<R<2**62 and 5*P>B)
check("LIMIT: usize = 1 << 26" in source)
certificates=[(P,3,[2]*37+[479,70051]),(Q,19,[2]*34+[3,277,323027]),
              (R,3,[2]*33+[311,1726273])]
for m,g,factors in certificates:
    check(math.prod(factors)==m-1 and pow(g,m-1,m)==1)
    for t in set(factors):
        check(t>=2 and all(t%j for j in range(2,math.isqrt(t)+1)))
        check(math.gcd(pow(g,(m-1)//t,m)-1,m)==1)
    for j in range(1,28):
        length=1<<j
        check((m-1)%length==0)
        w=pow(g,(m-1)//length,m)
        check(pow(w,length//2,m)==m-1 and pow(w,length,m)==1)
        check((2**(128-j)*length-W**2)%m==0)
    check((m*(m-2)+1)%W==0)
    # h=1 uses Montgomery one. After cancellation W * (out - x)
    # is a multiple of m. W has a checked inverse modulo every prime.
    inv=pow(W,-1,m)
    check(W*inv % m == 1)
    diff,k=z.Reals("diff k")
    prove(f"unit twiddle lift {m}", [W*diff==k*m],
          diff==m*(inv*k-((W*inv-1)//m)*diff), "QF_LRA")
    x,out,k=z.Ints("x out k")
    prove(f"canonical unit twiddle {m}",
          [digit(x,m),digit(out,m),out-x==k*m],out==x,"QF_LIA")
    print("PASS Lucas certificate and 27 transform orders",m)
    # Explicit carry witness for exact cancellation of the Montgomery low word.
    x,k=z.Reals("x k")
    prove(f"Montgomery cancellation {m}",[],
          x+(x*(m-2)-k*W)*m==W*(x*((m*(m-2)+1)//W)-k*m))
x,y,t,m=z.Reals("x y t m")
prove("Montgomery headroom and one reduction",
      [2<=m,m<2**62,digit(x,m),digit(y,m),digit(t,W)],
      z.And(x*y+t*m<W*W,x*y+t*m<2*m*W))
# The identities are integer polynomial identities, so reduction modulo each
# prime preserves them. They are induction steps for radix-2 transforms.
x,y,w,z0,z1=z.Reals("x y w z0 z1")
prove("DIF even and odd decomposition",[],z.And(
    x*z0+y*z0==(x+y)*z0,x*w*z1-y*w*z1==((x-y)*w)*z1))
prove("DIT conjugate-index butterfly",[],z.And(
    (x+y*w)+(x-y*w)==2*x,(x+y*w)-(x-y*w)==2*y*w))
S,u,v=z.Reals("S u v")
prove("geometric sum doubling",[(w-1)*S==u-1],(w-1)*S*(1+u)==u*u-1)
prove("convolution monomial product",[],(x*u)*(y*v)==(x*y)*(u*v))
check((1<<26)*(B-1)**2 < P*Q*R)
# t, u are the two mixed-radix digits after modular reduction.
a,b,c,t,u,i,j=z.Reals("a b c t u i j")
coeff=a+P*(t+Q*u)
prove("mixed radix congruences",
      [P*t==b-a+i*Q,P*Q*u==c-a-P*t+j*R],
      z.And(coeff-a==P*(t+Q*u),coeff-b==Q*(i+P*u),coeff-c==R*j))
prove("CRT range", [digit(a,P),digit(t,Q),digit(u,R)],z.And(coeff>=0,coeff<P*Q*R))
x,y,k=z.Ints("x y k")
prove("CRT uniqueness after coprime lifts",
      [digit(x,P*Q*R),digit(y,P*Q*R),x-y==k*(P*Q*R)],x==y,"QF_LIA")
l,h,c0,c1,k,d,v,w=z.Reals("l h c0 c1 k d v w")
prove("binary CRT carry accounting",
      [Q*u+t==h*B+l,P*l+a+c0==k*B+d,P*h+c1+k==w*B+v],
      coeff+c0+B*c1==d+B*(v+B*w))
prove("CRT splits below B squared",[digit(l,B),digit(h,B),digit(a,P),digit(c0,B),digit(c1,B),digit(k,B)],
      z.And(P*l+a+c0<B*B,P*h+c1+k<B*B))

# Four whole moduli can fit in an input word. Check the 4,2,1 cascade.
for m in (P,Q,R):
    x=z.Int("input")
    y=x
    for k in (4,2,1):
        y=z.If(y>=k*m,y-k*m,y)
    prove(f"input reduction {m}", [digit(x,B)], z.And(y==x%m,digit(y,m)), "QF_LIA")
x,y=z.BitVecs("x y",64)
c=z.BitVec("carry",64)
wide=lambda v:z.ZeroExt(1,v)
carry=lambda v:z.If(v,z.BitVecVal(B,65),z.BitVecVal(0,65))
prove("two step subtract",[z.ULE(c,1)],
      wide(x-y-c)+wide(c)+wide(y)==wide(x)+carry(z.Or(z.ULT(x,y),z.ULT(x-y,c))),"QF_BV")
prove("two step add",[z.ULE(c,1)],
      wide(x+y+c)+carry(z.Or(z.ULT(x+y,x),z.ULT(x+y+c,x+y)))==wide(x)+wide(y)+wide(c),"QF_BV")
x,y,s,c=z.Reals("left right slot carry")
prove("school product fits u128",[digit(v,B) for v in (x,y,s,c)],x*y+s+c<B*B)
# Each result word is re-packed into two 32-bit digits.
x=z.Int("limb")
prove("BigUint digit conversion",[digit(x,B)],x==x%(2**32)+2**32*(x/(2**32)),"QF_LIA")
# Karatsuba with arbitrary odd or even split, T=B^ceil(n/2), U=B^floor(n/2).
T,U,a,b,c,d=z.Reals("T U a b c d")
p=[2<=U,U<=T,digit(a,T),digit(c,T),digit(b,U),digit(d,U)]
mid=a*c+b*d-(a-b)*(c-d)
prove("Karatsuba recomposition",p,(a+T*b)*(c+T*d)==a*c+T*mid+T*T*b*d)
prove("absolute differences fit low width",p,z.And(a-b<T,b-a<T,c-d<T,d-c<T))
prove("unsigned middle and extra carry digit",p,z.And(mid>=0,mid<2*T*T,a*c+b*d<2*T*T))
prove("final product width",p,(a+T*b)*(c+T*d)<T*T*U*U)

print(count, "coefficient product obligations proved plus three Lucas certificates")
