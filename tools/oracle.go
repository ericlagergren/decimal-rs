// Run from a checkout of github.com/ericlagergren/decimal.
package main

import (
	"bufio"
	"fmt"
	d "github.com/ericlagergren/decimal"
	"math/rand"
	"os"
)

func main() {
	out := bufio.NewWriter(os.Stdout)
	defer out.Flush()
	rng := rand.New(rand.NewSource(1739))
	value := func() *d.Big {
		digits := []int{1, 7, 16, 19, 20, 34, 38, 39, 67, 120}[rng.Intn(10)]
		s := make([]byte, digits)
		for i := range s {
			s[i] = byte('0' + rng.Intn(10))
		}
		text := fmt.Sprintf("%se%d", s, rng.Intn(101)-50)
		if rng.Intn(2) == 0 {
			text = "-" + text
		}
		x, ok := new(d.Big).SetString(text)
		if !ok {
			panic(text)
		}
		return x
	}
	for i := 0; i < 2500; i++ {
		x, y, z := value(), value(), value()
		if y.Sign() == 0 {
			y = d.New(1, 0)
		}
		p := []int{1, 7, 16, 34, 50, 80}[rng.Intn(6)]
		mode := rng.Intn(7)
		c := d.Context{Precision: p, RoundingMode: d.RoundingMode(mode)}
		check := func(name string, r *d.Big) {
			flags := r.Context.Conditions
			fmt.Fprintln(out, name, p, mode, x, y, z, r, flags&d.Rounded != 0, flags&d.Inexact != 0)
		}
		check("add", c.Add(new(d.Big), x, y))
		check("sub", c.Sub(new(d.Big), x, y))
		check("mul", c.Mul(new(d.Big), x, y))
		check("div", c.Quo(new(d.Big), x, y))
		check("fma", c.FMA(new(d.Big), x, y, z))
	}
}
