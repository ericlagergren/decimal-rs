package main

import (
	"fmt"
	"os"
	"strconv"
	"time"

	d "github.com/ericlagergren/decimal"
)

var sink *d.Big

func main() {
	p, err := strconv.Atoi(os.Args[5])
	if err != nil {
		panic(err)
	}
	c := d.Context{Precision: p}
	x, ok := new(d.Big).SetString(os.Args[3])
	if !ok {
		panic("x")
	}
	y, ok := new(d.Big).SetString(os.Args[4])
	if !ok {
		panic("y")
	}
	z := new(d.Big)
	f := map[string]func(*d.Big, *d.Big, *d.Big) *d.Big{"add": c.Add, "mul": c.Mul, "div": c.Quo}[os.Args[2]]
	for n := 32; ; n *= 2 {
		start := time.Now()
		for i := 0; i < n; i++ {
			sink = f(z, x, y)
		}
		elapsed := time.Since(start)
		if elapsed >= 10*time.Millisecond {
			fmt.Println(n, elapsed.Nanoseconds(), sink)
			return
		}
	}
}
