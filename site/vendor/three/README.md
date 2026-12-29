# three.js 0.188.0

From the npm package `three`, MIT (see `LICENSE`). `vendor.py` checks the package against its pinned hash and
minifies each file by itself; the modules and their names are unchanged. Together the two main files are 784 kB,
200 kB with gzip.

A page that uses it needs this before its first module script (paths relative to the page):

```html
<script type="importmap">
  { "imports": { "three": "./vendor/three/three.module.js", "three/addons/": "./vendor/three/addons/" } }
</script>
```

Addons: `lines/Line2.js` draws wide lines, with `LineGeometry`, `LineMaterial`, `LineSegments2` and
`LineSegmentsGeometry`. Add others in `vendor.py`.
