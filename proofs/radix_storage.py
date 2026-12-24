"""Prove the arithmetic contracts of the div19 fast paths with Z3.
Free variables are universally quantified by checking negation for unsat.
Real relaxations cover all integers satisfying the stated digit bounds.
No finite sampling, axioms or assumed correction count.
"""
import z3 as z

B = 10**19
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

# Bit-precise add/sub, including overflow of the low machine word when 2B>W.
x,y,c=z.BitVecs("x y c",64)
wide=lambda v:z.ZeroExt(1,v)
p=[z.ULT(x,B),z.ULT(y,B),z.ULE(c,1)]
v=wide(x)+wide(y)+wide(c)
carry=z.UGE(v,B)
a=x+y+c-z.If(carry,z.BitVecVal(B,64),z.BitVecVal(0,64))
prove("u64 modular sum and carry",p,z.And(z.ULT(a,B),wide(a)+z.If(carry,z.BitVecVal(B,65),z.BitVecVal(0,65))==v),"QF_BV")
borrow=z.ULT(x,y+c)
a=x-y-c+z.If(borrow,z.BitVecVal(B,64),z.BitVecVal(0,64))
prove("u64 modular difference and borrow",p,z.And(z.ULT(a,B),wide(a)+wide(y)+wide(c)==wide(x)+z.If(borrow,z.BitVecVal(B,65),z.BitVecVal(0,65))),"QF_BV")

# Fixed reciprocal split and the independent-carry multiply stage.
H,J=z.Reals("H J")
M,K=divmod(W*W,B)
P=H*W+J
Z=H*M+J
prove("split approximation within one quotient unit",
      [H>=0,digit(J,W),P<B*B],z.And(P*W>=Z*B,P*W-Z*B<W*B,Z<W*W))
f,e=z.Reals("f e")
r=B*(f+e-1)
prove("split low word sign test",[0<=f,f<1,0<=e,e<1],
      z.And(r>=-B,r<B,z.If(r<0,r+W>W*f,r<=W*f)))
x,y,s,c,h,l=z.Reals("x y s c h l")
p=[digit(t,B) for t in (x,y,s,c)]
prove("school product fits and leaves headroom",p,z.And(x*y+s<B*B,x*y+s+c<B*B,B*B<2**128))
p += [x*y+s==h*B+l,digit(h,B),digit(l,B)]
for flag in [0,1]:
    t=l+c-flag*B
    prove(f"independent multiply carry {flag}",p+[digit(t,B)],
          z.And(0<=h+flag,h+flag<B,(h+flag)*B+t==x*y+s+c))

# Karatsuba with arbitrary odd or even split, T=B^ceil(n/2), U=B^floor(n/2).
T,U,a,b,c,d=z.Reals("T U a b c d")
p=[2<=U,U<=T,digit(a,T),digit(c,T),digit(b,U),digit(d,U)]
mid=a*c+b*d-(a-b)*(c-d)
prove("Karatsuba recomposition",p,(a+T*b)*(c+T*d)==a*c+T*mid+T*T*b*d)
prove("absolute differences fit low width",p,z.And(a-b<T,b-a<T,c-d<T,d-c<T))
prove("unsigned middle and extra carry digit",p,z.And(mid>=0,mid<2*T*T,a*c+b*d<2*T*T))
prove("final product width",p,(a+T*b)*(c+T*d)<T*T*U*U)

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

# The first two base-10^19 words always fit. Beyond three canonical
# words, the leading word contributes at least B^3, which exceeds u128.
if not (B*B<=2**128<B**3):
    raise RuntimeError("inline width")
a,b,c=z.Reals("lo hi top")
prove("canonical three-word inline threshold",
      [digit(a,B),digit(b,B),c>=0,c<=B-1],
      z.And((c*B+b)*B+a==a+B*b+B*B*c, c*B+b<2**128))
x,y,R=z.Reals("x y radix")
prove("bridge split and join", [R>=2,x>=0,digit(y,R)],z.And(x*R<=x*R+y,x*R+y<(x+1)*R))
prove("digit packing",[digit(x,B//10),digit(y,10)],z.And(x*10+y>=0,x*10+y<B))
prove("canonical length order",[R>=2,digit(x,R),y>=R],x<y)
a,b,t=z.Reals("leading lower unit")
# The guard is integral, hence either <=4, equal to 5 or >=6.
prove("round by the guard digit and sticky tail",
      [t>=1,digit(a,10),digit(b,t),z.Or(a<=4,a==5,a>=6)],
      z.And((a*t+b<5*t)==(a<5),(a*t+b==5*t)==z.And(a==5,b==0)))
Q,X,E,L,H,T=z.Reals("Q X E L H T")
prove("rectangular carry bound",
      [L>=1,H>=2,T>=H,digit(Q,L),digit(X,H),digit(E,T)],
      z.And(Q*E+X*E*L==(Q+L*X)*E,Q*E+X*E*L<L*H*T))

# Scratch::reduce strips "skip" low zero words from the modulus. The
# divider overwrites the high dividend with its remainder. The untouched
# low words complete the original remainder, including a one-word divisor.
U,D,Q,R,L,T=z.Reals("U D Q R L T")
prove("in-place shifted remainder",
      [T>=1,D>=1,digit(L,T),digit(R,D),U==Q*D+R],
      z.And(U*T+L==Q*(D*T)+(R*T+L),digit(R*T+L,D*T)))

# k+1 quotient words followed by exactly the requested division_space.
skip,w,work,held=z.Ints("skip w work held")
prove("scratch split and retained suffix",
      [n>=m,m>skip,skip>=0,k==n-m,work>=0,held>=k+1+work],
      z.And((n-skip)-(m-skip)==k,skip+(m-skip)==m,k+1<=n,
            k+1+work<=held,held-(k+1)>=work),"QF_LIA")
# space(w) <= 16w. Newton needs at least four full quotient windows.
# Bound the combined word count before Vec checks the byte capacity.
prove("combined quotient and workspace word count",
      [m>=2,k>=0,n==m+k,w==z.If(k<(m+1)/2,k,(m+1)/2),
       z.Or(work==0,z.And(k>=16,3*w<=work,work<=19*w),
            z.And(k>=4*m,m>=2048,work==21*m+6))],
      z.And(k+1+work<=8*n,z.Implies(k>=16,w>0)),"QF_LIA")
print(f"{count} decimal storage and arithmetic obligations proved using Z3 {z.get_version_string()}")
