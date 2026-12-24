import unittest

from run import pairs, read


class Comparison(unittest.TestCase):
    def test_same_results(self):
        a = read("case,10,120,abc,0,0")
        b = read("case,10,130,abc,0,0")
        self.assertEqual(list(pairs(a, b)), [('case', 12.0, 13.0)])

    def test_invalid_samples(self):
        for sample in ['', 'a,0,12,x,0,0', 'a,1,0,x,0,0',
                       'a,1,10,x,0,0\na,1,12,x,0,0']:
            with self.assertRaises(ValueError):
                read(sample)

    def test_changes(self):
        a = read("case,10,120,abc,0,0")
        for b in ["other,10,120,abc,0,0", "case,10,120,def,0,0", "case,11,120,abc,0,0"]:
            with self.assertRaises(ValueError):
                list(pairs(a, read(b)))


if __name__ == '__main__':
    unittest.main()
