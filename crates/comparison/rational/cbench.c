#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <gmp.h>
#include <flint/fmpq.h>

#define LEN 32
static mpq_t ga[LEN], gb[LEN], gz;
static fmpq_t fa[LEN], fb[LEN], fz;
void setup(void) {
  fprintf(stderr, "GMP %s, FLINT %s\n", gmp_version, flint_version);
  for (int i=0;i<LEN;i++) {
    mpq_init(ga[i]);mpq_init(gb[i]);fmpq_init(fa[i]);fmpq_init(fb[i]);
  }
  mpq_init(gz); fmpq_init(fz);
}
void cleanup(void) {
  for (int i=0;i<LEN;i++) {
    mpq_clear(ga[i]);mpq_clear(gb[i]);fmpq_clear(fa[i]);fmpq_clear(fb[i]);
  }
  mpq_clear(gz); fmpq_clear(fz);
}
void set_input(int i,const char *x,const char *y){
  if(mpq_set_str(ga[i],x,10)||mpq_set_str(gb[i],y,10))abort();
  mpq_canonicalize(ga[i]);mpq_canonicalize(gb[i]);
  fmpq_set_mpq(fa[i],ga[i]);fmpq_set_mpq(fb[i],gb[i]);
}
#define WORK(fn,a,b,z,init,clear) do { \
  for (int j=0;j<rounds;j++) for(int i=0;i<LEN;i++){ \
    if(fresh){init(tmp);fn(tmp,a[i],b[i]);clear(tmp);} \
    else fn(z,a[i],b[i]); \
  } \
} while(0)
#define EXEC(prefix,a,b,z) do { \
  prefix##_t tmp; \
  switch(op){ \
    case 0: WORK(prefix##_add,a,b,z,prefix##_init,prefix##_clear);break; \
    case 1: WORK(prefix##_sub,a,b,z,prefix##_init,prefix##_clear);break; \
    case 2: WORK(prefix##_mul,a,b,z,prefix##_init,prefix##_clear);break; \
    case 3: WORK(prefix##_div,a,b,z,prefix##_init,prefix##_clear);break; \
  } \
} while(0)
void run_c(int which,int op,int rounds,int fresh){
  if(which==0) EXEC(mpq,ga,gb,gz);
  else EXEC(fmpq,fa,fb,fz);
}
#define ONE(prefix,a,b,z) do { \
  switch(op){ \
    case 0:prefix##_add(z,a[i],b[i]);break; \
    case 1:prefix##_sub(z,a[i],b[i]);break; \
    case 2:prefix##_mul(z,a[i],b[i]);break; \
    case 3:prefix##_div(z,a[i],b[i]);break; \
  } \
} while(0)
void check_c(int i,int op,const char *expected){
  ONE(mpq,ga,gb,gz);
  ONE(fmpq,fa,fb,fz);
  char *g=mpq_get_str(NULL,10,gz);
  char *f=fmpq_get_str(NULL,10,fz);
  if(strcmp(expected,g)||strcmp(expected,f)){fprintf(stderr,"bad C arithmetic\n");abort();}
  free(g);flint_free(f);
}

// Reuse the numerators of the initialized rational arrays for integer inputs.
void run_gcd(int which, int rounds) {
  for (int j=0; j<rounds; ++j) {
    for (int i=0; i<LEN; ++i) {
      if (which == 0)
        mpz_gcd(mpq_numref(gz),mpq_numref(ga[i]),mpq_numref(gb[i]));
      else
        fmpz_gcd(fmpq_numref(fz),fmpq_numref(fa[i]),fmpq_numref(fb[i]));
    }
  }
}
void check_gcd(int i, const char *expected) {
  mpz_gcd(mpq_numref(gz),mpq_numref(ga[i]),mpq_numref(gb[i]));
  fmpz_gcd(fmpq_numref(fz),fmpq_numref(fa[i]),fmpq_numref(fb[i]));
  char *g=mpz_get_str(NULL,10,mpq_numref(gz));
  char *f=fmpz_get_str(NULL,10,fmpq_numref(fz));
  if (strcmp(expected,g) || strcmp(expected,f)) abort();
  free(g);
  flint_free(f);
}
