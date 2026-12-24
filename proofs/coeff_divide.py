"""Prove the arithmetic contracts of the binary BZ and truncated division with Z3.
Free variables are universally quantified by checking negation for unsat.
Real relaxations cover all integers satisfying the stated digit bounds.
No finite sampling, axioms or assumed correction count.
"""
import z3 as z

B = 2**64
W = 2**64
count = 0

def prove(name, pre, goal, logic="QF_NRA"):
    global count
    s = z.SolverFor(logic)
    s.set(timeout=15000)
    s.add(*pre)
    if s.check() != z.sat:
        raise RuntimeError(f"{name}: inconsistent or undecided premises")
    s.add(z.Not(goal))
    result = s.check()
    if result != z.unsat:
        raise RuntimeError(f"{name}: {s.model() if result==z.sat else s.reason_unknown()}")
    count += 1
    print("PASS",name,flush=True)

def digit(x,b):
    return z.And(0<=x, x<=b-1)

# Let L=B^t, D be the k+1 retained limbs, C=B^k.
# U=P*L+F, V=D*L+E, P=X*C+Y, and U<C*V. Sizes are unbounded.
L,D,C,E,F,X,Y,q,R=z.Reals("L D C E F X Y q R")
V=D*L+E
P=X*C+Y
A=P*L+F
common=[L>=2,C>=2,D>=C,digit(E,L),digit(F,L),digit(Y,C),X>=0,A<C*V]
prove("high prefix cannot exceed D",common+[X>=D],X<D+1)
prove("strict prefix division fits",common+[X<=D-1],P<C*D)
prove("saturated prefix residual",common+[X==D],P-(C-1)*D==D+Y)
# The two prefix branches establish exactly these contracts.
for saturated in [False,True]:
    if saturated:
        hyp=[P>=C*D,q==C-1,R==D+Y,X==D]
    else:
        hyp=[P==q*D+R,digit(R,D),digit(q,C),X<=D-1]
    residual=R*L+F-q*E
    prove(f"prefix identity and one add-back, clamp={saturated}",common+hyp,
          z.And(A==q*V+residual,-V<residual,residual<V))
# An m+1 digit unsigned field is used for a signed residual modulo B^(m+1).
A,V,R,q,N=z.Reals("A V R q N")
p=[N>V,V>0,-V<R,R<V,A==q*V+R,A>=0,q>=0]
prove("guard digit signals negative residual",p,
      z.If(R<0,z.And(B*N+R>=(B-1)*N,B*N+R<B*N),z.And(R>=0,R<N)))
prove("single add-back is exact",p+[R<0,q>=1],
      z.And(A==(q-1)*V+(R+V),R+V>=0,R+V<V))
prove("no decrement at zero",p+[q==0],R>=0)

# A pair of disjoint tail products, separated by one product width S.
# This is the induction step for each even or odd pass.
S,r0,r1,p0,p1,b0,b1,t0,t1=z.Reals("S r0 r1 p0 p1 b0 b1 t0 t1")
prove("chunked subtract and pending debt",
      [S>=2,r0-p0==t0-b0*S,r1-p1-b0==t1-b1*S],
      (r0+r1*S)-(p0+p1*S)==t0+t1*S-b1*S*S)
T,q0,q1,r0,r1,H,Y,V=z.Reals("T q0 q1 r0 r1 H Y V")
prove("compose two recursive divisions",
      [T>=2,V>0,digit(Y,T),digit(r1,V),digit(r0,V),H==q1*V+r1,r1*T+Y==q0*V+r0],
      z.And(H*T+Y==(q1*T+q0)*V+r0,r1*T+Y<V*T))

n,m,k,h,t,j=z.Ints("n m k h t j")
prove("Karatsuba slice and recursion bounds",[n>=8,h==(n+1)/2],
      z.And(0<n-h,n-h<=h,h<n,2*h+1<=2*n-h,2*(n-h)<=2*h),"QF_LIA")
prove("split quotient widths and guard capacity",[k>=8,k<=m,h==k/2],
      z.And(h<k,k-h<k,h>=2,k-h<=(m+1)/2,m>=k-h+2),"QF_LIA")
prove("tail product fits guard window",[k>=2,m>=k+2,t==m-k-1,j>=0,j<t],
      j+k+z.If(t-j<k,t-j,k)<=m+1,"QF_LIA")
# The guard is a single radix limb even when adding D in the saturated case.
D,C,L,N,Y,F=z.Reals("D C L N Y F")
prove("saturation guard capacity",
      [D>=C,C>=2,L>=2,N>=(D+1)*L,digit(Y,C),digit(F,L)],
      (D+Y)*L+F<2*N)
# A product in a block fits k+t digits, including the last short block.
A,H,P,Q=z.Reals("A H P Q")
prove("rectangular tail product width",
      [A>=2,H>=2,digit(P,A),digit(Q,H)],z.And(P*Q>=0,P*Q<A*H))
# Algebraic recurrence for the original tail E=e0+S*E1.
E0,E1,G,S,Q=z.Reals("E0 E1 G S Q")
prove("tail product distributivity", [S>=2],
      G-Q*(E0+S*E1)==(G-Q*E0)-S*(Q*E1))
# s(w)=4 ceil(w/2)+2+s(ceil(w/2)); the induction hypothesis s(h)<=6h.
prove("linear Karatsuba workspace",
      [n>=8,h==(n+1)/2],4*h+2+6*h<=6*n,"QF_LIA")
prove("short quotient retained prefix shrinks",
      [k>=8,2*k<=m],z.And(k+1<m,k>(k+1)/2),"QF_LIA")
# The same high-prefix lemma applies to the leaf on setting C=B.
# Shift the prefix only. Subtraction and the add-back remain unscaled.
X,D,S,q,R=z.Reals("X D S q R")
prove("scaling preserves the leaf estimate bound",
      [S>=1,D>0,S*X==q*(S*D)+R, -S*D<R,R<S*D],
      z.And(-D<X-q*D,X-q*D<D))
prove("normalization preserves quotient fit",
      [S>=1,D>0,X>=0,X<B*D],S*X<B*(S*D))
# The maximal high word implies a zero low word, so subtraction cannot borrow.
x,y,c,t=z.Ints("word digit debt high")
prove("multiply-subtract carry fits",
      [digit(x,B),digit(y,B),digit(c,B),t==(x*y+c)/B],
      z.And(t>=0,t<B,z.Implies(t==B-1,x*y+c==t*B)), "QF_NIA")
# A leading quotient word and the two magnitudes occupy exactly 2n+1 words.
prove("adapter and partial block workspace",
      [n>=m,m>=128,k==n-m,k>=64,h==(m+1)/2],
      z.And(n+m+(k+1)==2*n+1,h<=m,2*h>=m),"QF_LIA")
# Q is the already consumed prefix, X the next chunk, L its offset
# radix and H its width radix. The fragment E has width radix T.
Q,X,E,L,H,T=z.Reals("Q X E L H T")
prove("rectangular fragment prefix and carry bound",
      [L>=1,H>=2,T>=H,digit(Q,L),digit(X,H),digit(E,T)],
      z.And(Q*E+X*E*L==(Q+L*X)*E,Q*E+X*E*L<L*H*T))
prove("rectangular temporary and output slices",
      [t>=1,k>=2*t,j>=0,j<k],
      j+t+z.If(t<k-j,t,k-j)<=k+t,"QF_LIA")
print(f"{count} binary division obligations proved using Z3 {z.get_version_string()}")
