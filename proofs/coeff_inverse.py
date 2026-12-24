"""Unbounded arithmetic contracts for Newton and Barrett on binary words.
Run from the crate root with Python and z3-solver installed.
"""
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

def digit(x, radix):
    return z.And(x>=0, x<=radix-1)

n,h=z.Ints("n h")
prove("reciprocal workspace",[n>=2,h>=2*n,h<4*n],
      z.And(4*n+3*h<=16*n,2*(2*n+2)+4*n+3*h<=20*n+4,
            2*n+3+4*n+3*h<=20*n+4, (n+2)+(20*n+4)==21*n+6),"QF_LIA")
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
# R from the previous block and x the next n input words.
x=z.Real("next_window")
prove("window precondition and step", [C>=2,D>0,digit(x,C),digit(R,D),R*C+x==q*D+r],
    z.And(R*C+x<D*C, (a*D+R)*C+x==(a*C+q)*D+r))
print(count,"reciprocal division obligations proved")
