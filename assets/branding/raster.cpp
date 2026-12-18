#include <algorithm>
#include <cmath>
#include <limits>

extern "C" void medusa_raster(int w, int h, int nf, const float *xyz,
                              const int *tri, int *hits, float *depth,
                              float *weights) {
  std::fill_n(hits, w * h, -1);
  std::fill_n(depth, w * h, -std::numeric_limits<float>::infinity());
  for (int i = 0; i < nf; ++i) {
    const float *a = xyz + 3 * tri[3 * i], *b = xyz + 3 * tri[3 * i + 1],
                *c = xyz + 3 * tri[3 * i + 2];
    const float ux = b[0] - a[0], uy = b[1] - a[1], vx = c[0] - a[0],
                vy = c[1] - a[1];
    const float d = ux * vy - uy * vx;
    if (std::abs(d) < 1.e-7f)
      continue;
    const int x0 =
        std::max(0, (int)std::ceil(std::min({a[0], b[0], c[0]}) - 0.5f));
    const int y0 =
        std::max(0, (int)std::ceil(std::min({a[1], b[1], c[1]}) - 0.5f));
    const int x1 =
        std::min(w - 1, (int)std::floor(std::max({a[0], b[0], c[0]}) - 0.5f));
    const int y1 =
        std::min(h - 1, (int)std::floor(std::max({a[1], b[1], c[1]}) - 0.5f));
    const float id = 1.f / d;
    for (int y = y0; y <= y1; ++y) {
      for (int x = x0; x <= x1; ++x) {
        const float dx = x + 0.5f - a[0], dy = y + 0.5f - a[1];
        const float t = (dx * vy - dy * vx) * id, u = (ux * dy - uy * dx) * id;
        if (t < 0.f || u < 0.f || t + u > 1.f)
          continue;
        const float z = a[2] + t * (b[2] - a[2]) + u * (c[2] - a[2]);
        const int cell = y * w + x;
        if (z <= depth[cell])
          continue;
        depth[cell] = z;
        hits[cell] = i;
        if (weights) {
          weights[2 * cell] = t;
          weights[2 * cell + 1] = u;
        }
      }
    }
  }
}
