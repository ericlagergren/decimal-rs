"""Unbounded arithmetic contracts for Toom, the NTT, Newton and Barrett.
Run from the crate root with Python and z3-solver installed.
"""
import math
import re
from pathlib import Path
import z3 as z

B = 10**19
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
i,r,v=z.Reals("i r v")
for m in (2,3):
    # v is the residue of a digit on division by m, r the incoming carry.
    prove(f"decimal short division by {m}",[digit(v,m),digit(r,m),i>=0,i*m+v<B],
          z.And(r*B+i*m+v==m*(i+r*(B//m))+(v+r*(B%m)),v+r*(B%m)<m*m))
n,h=z.Ints("n h")
prove("Toom recursive workspace and offsets",[n>=12,h==(n+2)/3],
      z.And(16*(h+1)<=8*n,h+1<n,4*h+2<=2*n,0<n-2*h,n-2*h<=h),"QF_LIA")

prove("extended product includes both overhangs once",[],
      (a+b*T)*(c+d*T)==a*c+T*a*d+T*b*(c+d*T))
prove("extended row carry fits a limb",[digit(a,B),digit(b,B),digit(c,B),digit(d,B)],
      a*b+c+d<B*B)
prove("transform and Newton workspace",[n>=2,h>=2*n,h<4*n],
      z.And(4*n+3*h<=16*n,2*(2*n+2)+4*n+3*h<=20*n+4),"QF_LIA")

# Lucas certificates for the actual moduli. Complete factorization of p-1,
# trial primality for every small factor, exact modular powers and GCDs.
source=Path("crates/numkit/src/coeff/ntt.rs").read_text()
P,Q,R=[int(x.replace('_','')) for x in re.findall(r'const [PQR]: u64 = ([0-9_]+);',source)]
check(0<P<Q<R<2**62 and 3*P>B)
check("LIMIT: usize = 1 << 26" in source)
certificates=[(P,3,[2]*37+[479,70051]),(Q,19,[2]*34+[3,277,323027]),
              (R,3,[2]*33+[311,1726273])]
# radix::ntt::Plan uses the retained stride, even when n shrinks.
# The two mutable output residues and the spectra occupy 4*limbs+2*n.
stride,limbs,index,prime=z.Ints("stride limbs index prime")
prove("planned roots stay in their prime slice and scratch fits",
      [0<=index,index<n,n<=stride,stride<=32768,0<=prime,prime<3,
       0<limbs,limbs<=n],
      z.And(prime*stride<=prime*stride+index,
            prime*stride+index<(prime+1)*stride,(prime+1)*stride<=3*stride,
            3*stride*8<=768*1024,(4*limbs+2*n)*8<2**31),"QF_LIA")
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
        # table() halves a stage by selecting even powers. Squaring
        # the root therefore gives exactly the root of a fresh half-size
        # table. Induct over halvings for every shorter plan prefix.
        if j > 1:
            check(w*w % m == pow(g, (m-1)//(length//2), m))
    check((m*(m-2)+1)%W==0)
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
prove("decimal CRT carry accounting",
      [Q*u+t==h*B+l,P*l+a+c0==k*B+d,P*h+c1+k==w*B+v],
      coeff+c0+B*c1==d+B*(v+B*w))
prove("CRT splits below B squared",[digit(l,B),digit(h,B),digit(a,P),digit(c0,B),digit(c1,B),digit(k,B)],
      z.And(P*l+a+c0<B*B,P*h+c1+k<B*B))

# Newton. H=B^h, K=B^(n-h), C=H*K, D=V*K+t. s=floor(H^2/V).
H,K,V,t,s,c,E,D,C=z.Reals("H K V t s c E D C")
p=[H>=B,K>=1,V>=H/B,V<H,digit(t,K),digit(c,V),s>=0,V*s+c==H*H]
prove("prefix reciprocal size",p,s<=B*H)
prove("signed Newton residual identity",[V*s+c==H*H],
      H*H*K-(V*K+t)*s==c*K-s*t)
prove("signed Newton residual capacity",
      [H>=1,K>=1,c>=0,c<H,0<=s,s<=B*H,t>=0,t<K],z.And(c*K-s*t<B*H*K,c*K-s*t> -B*H*K))
# Expand instead of using a division operator in a nonlinear solver.
prove("Newton error is a square",[],C*C*H*H-D*(s*C*H+s*(C*H-s*D))==(C*H-s*D)**2)
prove("guard precision ensures error below one unit",
      [C>0,E<B*C,E> -B*C,D>=C/B,H>=1,H*H>=C*B**4],E*E<D*H*H)
h=z.Int("prefix_width")
prove("guard precision exponent",[n>24,h==(n+1)/2+2],
      z.And(h+2<=n,h<n,2*h>=n+4),"QF_LIA")
x,y=z.Reals("x y")
prove("negative correction uses negative ceiling",[y<x,x<y+1],z.And(-y-1< -x,-x< -y))
a,b,d=z.Reals("a b d")
prove("one Newton adjustment",[d>0,b*d<=a,a<(b+2)*d],
      z.If((b+1)*d<=a,z.And((b+1)*d<=a,a<(b+2)*d),z.And(b*d<=a,a<(b+1)*d)))

# Barrett. S=B^(n-1), M=B^(n+1), S*M=C^2, S<=D<C.
A,S,M,a,e,r,f,mu,q,D=z.Reals("A S M a e r f mu q D")
prove("Barrett product identity",[],
      (a*S+e-q*D)*M==a*(S*M-mu*D)+e*M+(a*mu-q*M)*D)
prove("Barrett high word bound",[M>0,S>0,a*S<=A,A<S*M],a<M)
prove("Barrett residual below 3D",
      [M>0,D>0,0<=a,a<M,0<=r,r<D,0<=e,e<D,0<=f,f<M],
      z.And(a*r+e*M+f*D>=0,a*r+e*M+f*D<3*D*M))
R,D=z.Reals("R D")
adj=z.If(R>=2*D,2,z.If(R>=D,1,0))
prove("two corrections give the Euclidean remainder",[D>0,0<=R,R<3*D],
      z.And(R-adj*D>=0,R-adj*D<D))
prove("Barrett block quotient fits",[D>0,C>0,A<C*D,q*D<=A],q<C)
print(count,"large-kernel Z3 obligations proved plus three Lucas certificates")
