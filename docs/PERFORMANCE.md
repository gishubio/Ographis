# Performance

How long large data takes, and how much memory, in fixed cases. The data is made up by
the test itself, the same every time, so that the numbers can be compared between versions:
a version that is slower, or takes more memory, than the one before shows here.

```text
cargo test --release -p og-gdal --test performance -- --ignored --nocapture
```

Each case runs in a process of its own, so that its peak of memory is its own. The data is
made before the clock starts; the time is that of the run of the model, reading and writing
included. The results are printed as the table below and written to
`target/performance.csv`. `OG_PERF_ONLY=raster_slope,cloud_raster` runs only those.

Peak memory is read from Linux (VmHWM). On Windows the time is measured but not the memory,
which is shown as –. A peak written as `<1114` means that making the data took more than the
run, so the run's own is not known, only that it was lower.

| Case | What |
| --- | --- |
| points_join | 1 000 000 points from CSV joined to the 100 squares of 10 × 10 km they lie in, to GeoPackage |
| polygons_buffer | 200 000 small areas from CSV with WKT, their area and a buffer of 2 m, to GeoPackage |
| raster_slope | The slope of 4000 × 4000 heights (16 million cells), GeoTIFF to GeoTIFF |
| cloud_raster | 5 000 000 points from LAZ made a terrain model of 1 m cells, the mean height |
| dissolve_groups | 60 000 overlapping areas of 40 corners, dissolved in 400 blocks by a group attribute (0.96.2) |
| dissolve_districts | The same 60 000 areas dissolved in 120 districts of some 500 areas each (0.96.2) |
| dissolve_one | The same 60 000 areas dissolved into one (0.96.2) |
| dissolve_cover | 24 000 areas of land cover of eight kinds that cover the ground with shared, wavy edges, dissolved by kind (0.96.3) |
| geometry_check | 200 000 areas from CSV checked, every tenth crossing itself and repaired, to GeoPackage (0.96.9) |
| points_reproject | 1 000 000 points from CSV reprojected from SWEREF 99 TM to WGS 84, to GeoPackage (0.96.9) |
| cloud_reproject | 5 000 000 points from LAZ reprojected from SWEREF 99 TM to UTM 33N, to LAZ (0.96.9) |
| cloud_ground | 5 000 000 points from LAZ, a fifth of them above the ground, ground classified, to LAZ (0.96.9) |
| cloud_above | The same points, their height above the ground, to LAZ (0.96.9) |
| cloud_thin | The same points thinned to one in each cell of 0.5 m, to LAZ (0.96.9) |
| service_areas | Service areas within 1, 2 and 3 km of each of 40 facilities, on roads in a grid of 44 700 pieces, to GeoPackage (0.96.9) |
| allocate | 200 000 homes allocated to the nearest of 40 facilities along the same roads, to GeoPackage (0.96.9) |
| nearest | The nearest of 2 500 round areas to each of 200 000 points, to GeoPackage (0.96.9) |
| points_in_areas | 1 000 000 points placed in 2 500 round areas and counted, to GeoPackage (0.96.9) |
| contours | Contour lines every 10 m of a terrain of 4000 × 4000 cells, to GeoPackage (0.96.9) |
| hot_spots | Hot spots among 100 000 points with neighbours within 500 m, to GeoPackage (0.96.9) |
| autocorrelation | Spatial autocorrelation of 100 000 points, 8 nearest, 499 permutations, to GeoPackage (0.96.9) |
| round_shapes | 40 000 houses rounded by 2 m, to GeoPackage (0.96.9) |
| generalize_buildings | 40 000 houses joined into blocks where closer than 5 m, to GeoPackage (0.96.9) |
| overlay_areas | 24 750 parcels laid over 256 zones of 1 km, to GeoPackage (0.97.0) |
| topology | 24 750 parcels checked for overlaps and gaps, to GeoPackage (0.97.0) |
| slivers | 24 750 parcels, 2 250 slivers of 2 m merged into their neighbours, to GeoPackage (0.97.0) |

## Results

On Linux, two cores of an Intel Xeon at 2.1 GHz and 8 GB of memory, release build.

| Version | points_join | polygons_buffer | raster_slope | cloud_raster |
| --- | --- | --- | --- | --- |
| 0.94 | 6.1 s, 1 114 MB | 3.6 s, 820 MB | 2.5 s, 303 MB | 2.7 s, 208 MB |
| 0.95 | 6.4 s, 678 MB | 3.8 s, 490 MB | 2.8 s, 244 MB | 2.6 s, 197 MB |

In 0.96.2 the heavy vector tools work on every core. On the same two cores:

| Version | points_join | polygons_buffer | dissolve_groups | dissolve_one | raster_slope | cloud_raster |
| --- | --- | --- | --- | --- | --- | --- |
| 0.96.1 | 5.9 s, 723 MB | 3.2 s, 488 MB | 4.6 s, 352 MB | 4.2 s, 1 199 MB | 2.2 s | 2.3 s |
| 0.96.2 | 3.2 s, 750 MB | 2.0 s, 526 MB | 2.2 s, 364 MB | 2.1 s, 390 MB | 2.1 s, 303 MB | 2.2 s, 246 MB |

In 0.96.3 Dissolve finds first which areas touch, and merges clusters that touch rather
than groups. On the same two cores, from a run of all the cases:

| Version | points_join | polygons_buffer | dissolve_groups | dissolve_districts | dissolve_one | dissolve_cover | raster_slope | cloud_raster |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0.96.3 | 3.8 s, 786 MB | 1.8 s, 526 MB | 2.8 s, 368 MB | 2.5 s, 379 MB | 3.1 s, 394 MB | 2.8 s, 579 MB | 1.9 s, 303 MB | 2.2 s, 246 MB |

Land cover is what gained: the step of Dissolve in dissolve_cover takes 1.6 s, from 2.4 s
with the way of 0.96.2, and the rest of the case is reading the areas from CSV and
writing 18 039 parts. There every area touches its neighbours, so a group of a kind is
neither one cluster nor many apart, and finding the clusters on every core is what lets the
merging be shared. The other cases are within some tenths of a second of 0.96.2, which is
how much the times vary between runs on this computer; dissolve_one may be a little slower,
as finding the clusters is work that a single group does not need. A case run by itself with
`OG_PERF_CASE=dissolve_cover` and `OG_PERF_LOG=1` prints the time of each step;
`OG_PERF_KEEP=1` keeps the folder of the data.

Dissolving into one area now merges pieces of neighbours and then the pieces two by two,
rather than everything at once, and so holds a third of the memory.

Dissolving into a few groups of a few hundred areas each, as by municipality, first went
on one core whatever the computer: a run of groups was handed out whole to one core, and a
group of up to 1024 areas was merged in one go. dissolve_districts, 120 such groups, took
4.0 s with one core busy. Now the runs are as many as the cores can take, the largest
groups go first, and a group is merged in pieces by as many cores; the same case takes
2.7 s on the two cores, and should gain more with more cores. With more cores the
vector cases should go faster still; the raster and point cloud cases did not change.

What they say: a point cloud is kept compactly, about 30 bytes a point, and a raster as the
values of its cells. Features take more: a point with four attributes some 200 bytes, a
small area more. Up to 0.94 each step also kept what it made to the end of the run, and
reading a CSV and writing a GeoPackage each held a copy of the data besides. In 0.95 the
run lets go of what a step made once the steps after it have used it, as `og run` does (the
program keeps it, to show it), CSV is read and written without the copies, and GeoPackage is
written without one: the memory of the two cases of features fell by 40 %. Most of the time of
points_join is GDAL writing the GeoPackage and its spatial index, as long as ogr2ogr takes
for the same.

From 0.95 the cases run as `og run` does, letting go of what each step has made once it is
used. The times vary by some tenths of a second from run to run.

In 0.96.9 Check geometry, Reproject, Change height system and the tools of point clouds
work on every core: Classify ground points, Height above ground, Filter point cloud, Thin
point cloud, Building heights from points and LoD2 buildings from points. On the same two
cores, the whole case and, in brackets, the step of the tool itself:

| Version | geometry_check | points_reproject | cloud_reproject | cloud_ground | cloud_above | cloud_thin |
| --- | --- | --- | --- | --- | --- | --- |
| 0.96.8 | 1.4 s (1.1 s) | 3.3 s (0.3 s) | – (1.3 s on one core) | 4.2 s (1.2 s) | 4.2 s (0.9 s) | 5.1 s (2.2 s) |
| 0.96.9 | 1.0 s (0.7 s) | 3.2 s (0.2 s) | 3.7 s (0.7 s) | 3.8 s (0.9 s) | 3.7 s (0.6 s) | 3.2 s (0.5 s) |

The cases were new in 0.96.9; cloud_reproject was measured before only with the new code on
one core (`RAYON_NUM_THREADS=1`). Two cores give at most twice the speed of one, and the
tools gained some 1.5 to 1.9 times. Most of each case is reading and writing: a GeoPackage
of a million points takes 2.6 s to write, and LAZ is read and written on one core. Thin point
cloud gained most, and on one core as well: the cells are now sorted rather than looked up
one point at a time in a table. Height above ground fills the holes in the ground from
their edges, and now looks only at the cells still empty at each step rather than at all
of them, which counts where the ground has large holes, such as under buildings. The
results are the same as before, point for point. With more cores the tools should gain
more; the reading and writing will not.

Service areas, Allocate to nearest, Find nearest and Overlay points on areas work on every
core in 0.96.9 too: a search through the network for each facility, the way of each home to
its facility, and the nearest or the areas of each point. Measured with the code of 0.96.9 on
one core (`RAYON_NUM_THREADS=1`), which is how the tools worked before, and on two:

| Case | One core | Two cores |
| --- | --- | --- |
| service_areas | 7.8 s | 4.3 s |
| allocate | 3.2 s (2.6 s) | 1.8 s (1.2 s) |
| nearest | 0.85 s (0.3 s) | 0.67 s (0.2 s) |
| points_in_areas | 1.4 s (0.7 s) | 1.0 s (0.5 s) |

The whole case, and in brackets the step of the tool. Service areas is mostly the tool itself
and gains most. Allocate to nearest still searches the network once, from all the facilities
together, on one core; what follows is shared out.

Contour lines, Hot spots, Spatial autocorrelation, Round shapes, Generalize, Generalize
buildings and Snap work on every core in 0.96.9 as well. The step of the tool, on one core
and on two:

| Case | One core | Two cores |
| --- | --- | --- |
| contours | 11 s | 8.8 s |
| hot_spots | 0.8 s | 0.5 s |
| autocorrelation | 2.2 s | 1.0 s |
| round_shapes | 2.7 s | 1.1 s |
| generalize_buildings | 5.3 s | 4.7 s |

Contour lines share the heights among the cores, each group from a copy of the grid of its
own, at most about 1 GB of copies; each copy reads the whole grid, so the gain is largest
where there are many lines. Generalize buildings joins the buildings in one step, which
stays on one core; before 0.96.9 it also looked for the buildings in each block among all
the buildings, which an index now does. Spatial autocorrelation gives each permutation and
each feature a random order of its own, so that the result is the same on any number of
cores; its p-values differ a little from those of 0.96.8, as any other draw would.

Overlay areas, Check topology and Eliminate slivers work on every core in 0.97.0. Eliminate
slivers still merges one sliver at a time, in order, as each merge changes its neighbour;
what it shares out is the heavy part, each sliver put together with each neighbour as they
were at first, which it uses where neither has changed since, so that the result is the same
as on one core. The whole case, in a debug build, on one core and on two; the numbers of a
release build are to come:

| Case | One core | Two cores |
| --- | --- | --- |
| overlay_areas | 12.7 s | 7.6 s |
| topology | 2.8 s | 1.7 s |
| slivers | 1.2 s | 0.9 s |

GeoPackage is written with a cache of 256 MB for SQLite rather than its 2 MB, so that the
layer and its spatial index grow in memory: points_reproject wrote its million points in
2.3 s rather than 2.8 to 3.4 s, with some 100 MB more memory while writing. The cache is set
by `OGR_SQLITE_CACHE`, in MB, and the setting from outside is kept.

