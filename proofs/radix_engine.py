"""Local induction steps for the coefficient kernels. Run with Z3 4.15.4."""
import z3 as z

B, W = 10**19, 2**64

def prove(name, pre, result):
    s = z.Solver()
    s.set(timeout=20000)
    s.add(*pre)
    if s.check() != z.sat:
        raise ValueError(name + " inconsistent premises")
    s.add(z.Not(result))
    if s.check() != z.unsat:
        raise ValueError(name + " proof failed")
    print("PASS", name, flush=True)

# A column with at most m terms and carry < m*B has sum < m*B^2.
# There are fewer than W/8 words in any slice of u64.
m,carry,terms,wraps,low = z.Ints("m carry terms wraps low")
prove("diagonal sum and inductive carry",
      [1<=m,m<=W//8,0<=carry,carry<m*B,0<=terms,terms<=m*(B-1)**2,
       0<=low,low<W*W,wraps>=0,wraps*W*W+low==terms+carry],
      z.And(wraps<B,(terms+carry)/B<m*B,m*B<W*W))
a,b,h,l,q,r = z.Ints("a b h l q r")
prove("two reciprocal splits recover the column",
      [wraps*W+h==a*B+b,b*W+l==q*B+r,0<=r,r<B],
      wraps*W*W+h*W+l==(a*W+q)*B+r)
x,y,u,v,d,c,e,f = z.Reals("x y u v d c e f")
prove("paired multiply-subtract chains the borrow",
      [u-d*x-c==a-e*B,v-d*y-e==b-f*B],
      u+B*v-d*(x+B*y)-c==a+B*b-f*B*B)

x,y,c = z.BitVecs("x y c",64)
wide = lambda v:z.ZeroExt(1,v)
valid = [z.ULT(x,B),z.ULT(y,B),z.ULE(c,1)]
bias = x-B
t = bias+(y+c)
overflow = z.ULT(t,bias)
word = z.If(overflow,t,t+B)
prove("biased carry and residue",valid,
      z.And(z.ULT(word,B),wide(y+c)==wide(y)+wide(c),
            wide(word)+z.If(overflow,z.BitVecVal(B,65),z.BitVecVal(0,65))==wide(x)+wide(y)+wide(c)))
borrow = z.ULT(x,y+c)
word = z.If(borrow,x-y-c+B,x-y-c)
prove("borrow through common prefix or unmatched tail",valid,
      z.And(z.ULT(word,B),wide(word)+wide(y)+wide(c)==wide(x)+z.If(borrow,z.BitVecVal(B,65),z.BitVecVal(0,65))))

a,b,x,y,q,f,g = z.Reals("a b x y q f g")
# f and g include the dropped powers of B and the signed decimal shift.
# A floor on each endpoint supplies the two non-strict exterior bounds.
pre=[a>0,b>0,a<=x,x<a+1,b<=y,y<b+1,f>0,g>0,q>=0,
     q*g*(b+1)<=a*f,(a+1)*f<=(q+1)*g*b]
prove("strict floor enclosure and sticky bit",pre,
      z.And(q*g*y<x*f,x*f<(q+1)*g*y))
m,k=z.Ints("m k")
prove("skinny block guard and workspace",[16<=k,4*k<=m],
      z.And(k+1<m,m-k-1>=2*k,k<=(m+1)/2))

s,t,m,l,q,r,T = z.Reals("s t mid lo q rem T")
root = s*T+q
res = t*T+l-q*q
pre = [T>=2,s>=T,0<=q,q<=T,0<=t,t<=2*s-1,0<=l,l<=T-1]
prove("sqrt digit bound",[T>=2,s>=T,0<=r,r<=2*s,0<=m,m<T,
      2*s*q<=r*T+m],q<T+1)
prove("sqrt recomposition",[r*T+m==2*s*q+t],
      (s*s+r)*T*T+m*T+l==root*root+res)
prove("sqrt upper bound",pre,res<2*root+1)
prove("sqrt single correction",pre+[res<0],
      z.And(res+2*root-1>=0,res+2*root-1<2*(root-1)+1))
n,x,a=z.Reals("n x a")
prove("Newton step stays above floor root",[a>=0,x>0,n>=a*a],
      x*x+n>=2*a*x)
prove("Newton stop certifies root",[a>=0,x>0,n<(a+1)**2,a<=x,n>=x*x],x<a+1)

a,b,k,u,v,c=z.Ints("a b k u v c")
minimum=lambda a,b:z.If(a<=b,a,b)
prove("complementary product valuation",
      [a>=0,b>=0,k>0],minimum(k,minimum(a,b+k))==minimum(a,k))
prove("cancel shared tens and remaining primes",
      [a>=0,b>=0,u>=0,v>=0,c==minimum(minimum(a,b),minimum(u,v))],
      z.And(a-c-minimum(a-c,u-c)==a-minimum(a,u),
            b-c-minimum(b-c,v-c)==b-minimum(b,v)))
prove("minimal terminating scale",
      [a>=0,b>=0,k==z.If(a>b,a,b)],
      z.And(k-a>=0,k-b>=0,z.Or(k-a==0,k-b==0),z.Or(k-1<a,k-1<b)))
a,b,u,v=z.Reals("num den comp scale")
prove("exact scaling identity",[a>0,b>0,u>0,b*u==v],a*u*b==a*v)

w,c,r,u,l = z.Ints("word incoming radix upper lower")
prove("binary import reciprocal precondition",
      [0<=w,w<B,0<=c,c<W],w*W+c<B*W)
prove("binary import two-word spill",
      [B<=c,c<W],z.And(0<=c-B,c-B<B,c==(c-B)+B))
prove("binary export Horner bound",
      [0<=w,w<W,0<=c,c<B],z.And(w*B+c<W*B,W*B<W*W))
prove("conversion tree quotient and remainder",
      [r>0,u>=0,l>=0,l<r],z.And((u*r+l)/r==u,(u*r+l)%r==l))

a,b,c,d,k,m=z.Reals("a b c d k m")
prove("low decimal window", [m>0,k>=1,0<=b,b<=k-1,0<=c,c<m],
      z.And((a*k+b)*m+c==a*(k*m)+(b*m+c),b*m+c>=0,b*m+c<k*m))
prove("modular product step", [m>0],(a*m+b)*(c*m+d)==m*(a*c*m+a*d+b*c)+b*d)
prove("twice-divisor reduction preserves parity", [m>0],
      (2*a+b)*m+c==2*a*m+(b*m+c))
# Inductive hypothesis: c = b^k,
# d is the corresponding power of b². Extend the identity by one exponent.
prove("power of a square induction", [d==c*c],d*(b*b)==(c*b)*(c*b))
prove("odd power accumulator", [d==c*c],a*(b*c*c)==(a*b)*d)

s,u,p,n,q,r=z.Reals("s unit prefix n q r")
prove("upper root seed",[s>=0,u>0,p+1<=(s+1)**2,n<(p+1)*u*u],
      n<((s+1)*u)**2)
prove("root leaf exact residual",
      [n==s*q+r,s*s<=n,n<=(s+1)**2-1,s>=B,s<B*B,q>=s,0<=r,r<s],
      z.And(q<=s+2,(q-s)*s+r==n-s*s,n-s*s<W*W))
prove("leaf widths",[B<=s,s<=B*B-1,0<=q,q<=s+2],
      z.And(s+q<W*W,q<B**3))
wheel=3*7*11*13*17*19*23*29
a,b,c,d,k=z.Reals("a b c d k")
prove("small-factor residue bound",[0<=a,a<=wheel-1,0<=b,b<=wheel-1],a*(B%wheel)+b<W)
# Since 10*inverse is 1 mod wheel, cancel one factor at a time.
inv=pow(10,-1,wheel)
prove("cancel one ten modulo any divisor of wheel",
      [10*a==b*c,b*d==wheel],a==b*(inv*c-a*d*((10*inv-1)//wheel)))
x,y,d,c,h,l,u,v,e=z.Reals("x y d c h l u v e")
prove("scalar submul recurrence",
      [d*y+B-1-x==h*B+l,B-1-l-c==v-e*B],
      x-d*y-c==v-(h+e)*B)
prove("three-word leading prefix",
      [x>=0,0<=y,y<B,0<=u,u<B,0<=v,v<=9,y==10*d+v],
      z.And(x*B*B+y*B+u>=(x*(B//10)+d)*(10*B),
            x*B*B+y*B+u<(x*(B//10)+d+1)*(10*B)))

# Cyclic NTT repair. Full product length (including the carry slot) L+h=2n.
L,h,n,i,j = z.Ints("length overhang width left right")
cyc=[L>=16,h>0,4*h<=L,2*n==L+h]
pair=cyc+[0<=i,i<n,0<=j,j<n]
prove("only one wrap per term",pair,z.And(i+j<2*L,i+j<=L+h-2))
prove("wrapped terms use suffixes",pair+[i+j>=L],
      z.And(i>=n-h,j>=n-h,(i-(n-h))+(j-(n-h))==h+(i+j-L)))
prove("each suffix term lifts exactly once",cyc+[0<=i,i<h,0<=j,j<h,i+j>=h],
      z.And(i+n-h<n,j+n-h<n,i+j+2*(n-h)==L+(i+j-h),i+j<2*h))
p,l,r=z.Ints("prime low_residue high_residue")
v=z.If(l+r>=p,l+r-p,l+r)-r
prove("subtract wrapped coefficient before reconstruction",
      [p>0,0<=l,l<p,0<=r,r<p],z.If(v<0,v+p,v)==l)

# For S = u W^2 + x W + y, approximate W*S/B without forming S.
# I and D are the next two words of W/B after the implicit leading 1.
I = W**2//B - W
D = W**3//B % W
u,x,y,t,s0,s1,q,r = z.Ints("wraps upper lower fractional ext_lo ext_hi qhat residue")
dom=[0<=u,u<W//8,0<=x,x<W,0<=y,y<W,t*W<=y*I,y*I<(t+1)*W,
     u*D==s1*W+s0,0<=s0,s0<W]
mid=x*I+y+t+s0
whole=u*(W+I)+x+s1
S=u*W*W+x*W+y
A=whole*W+mid
prove("column reciprocal intermediate widths",dom,
      z.And(0<=mid,mid<W*W,u*D<W*W,0<=whole,whole+W+1<W*W))
prove("column estimate loses less than one word of residual headroom",dom,
      z.And(A*B<=S*W,S*W-A*B<(W-B)*W))
prove("floor estimate needs at most one increment",
      [A*B<=S*W,S*W-A*B<(W-B)*W,q*W<=A,A<(q+1)*W,r==S-q*B],
      z.And(0<=r,r<W,r<2*B,q+z.If(r>=B,1,0)==S/B))
prove("wrapping subtraction recovers the full column residue",
      [0<=r,r<W,r==S-q*B],(y-(q%W)*B)%W==r)

# Low zero words in the divisor need no arithmetic. The dividend low
# part is arbitrary and is retained in the remainder.
scale,d,q,r,a,l=z.Ints("scale divisor quotient rem high low_part")
prove("restore unaligned low remainder",
      [scale>=1,d>=1,q>=0,r>=0,r<d,0<=l,l<scale,a==q*d+r],
      z.And(a*scale+l==q*(d*scale)+r*scale+l,0<=r*scale+l,r*scale+l<d*scale))
width,terms,incoming,x,y,carry=z.Ints("width products debt dst digit carry_out")
bounds=[1<=width,width<W//8,0<=x,x<B,0<=terms,terms<=width*(B-1)**2,
        0<=incoming,incoming<width*B]
value=terms+incoming+B-1-x
prove("fused column fits the same accumulator",bounds,
      z.And(value<width*B*B,incoming+B-1-x<W*W,value>=0))
prove("complemented subtraction recurrence",bounds+[value==carry*B+y,0<=y,y<B],
      z.And(x-terms-incoming==B-1-y-carry*B,carry>=0,carry<width*B))
# At the last column the processed low positions have total weight T-1.
# The raw product fits B*T and the complemented destination adds at most T-1.
T,prod,comp,extra=z.Ints("final_weight raw_product complemented last_borrow")
prove("final column permits a full radix borrow",
      [T>0,0<=prod,prod<B*T,0<=comp,comp<T,carry*T<=prod+comp,
       prod+comp<(carry+1)*T],
      z.And(0<=carry,carry<=B))
prove("full borrow skips one limb",[0<=x,x<B,carry==B],
      x+B*extra-carry==x+B*(extra-1))
