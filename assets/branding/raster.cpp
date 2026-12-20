#include <algorithm>
#include <cmath>
#include <limits>

namespace {
struct Raster {
  int size;
  int *hits;
  float *depth;
  float *weights;
};

struct Triangle {
  const float *a;
  const float *b;
  const float *c;
  float ux;
  float uy;
  float vx;
  float vy;
  float inverse_area;
};

void write_sample(const Raster &raster, const Triangle &triangle, int face,
                  int x, int y) {
  const float dx = x + 0.5f - triangle.a[0];
  const float dy = y + 0.5f - triangle.a[1];
  const float t = (dx * triangle.vy - dy * triangle.vx) * triangle.inverse_area;
  const float u = (triangle.ux * dy - triangle.uy * dx) * triangle.inverse_area;
  if (t < 0.f || u < 0.f || t + u > 1.f)
    return;
  const float z = triangle.a[2] + t * (triangle.b[2] - triangle.a[2]) +
                  u * (triangle.c[2] - triangle.a[2]);
  const int cell = y * raster.size + x;
  if (z <= raster.depth[cell])
    return;
  raster.depth[cell] = z;
  raster.hits[cell] = face;
  raster.weights[2 * cell] = t;
  raster.weights[2 * cell + 1] = u;
}

void rasterize_triangle(const Raster &raster, const float *a, const float *b,
                        const float *c, int face) {
  const float ux = b[0] - a[0];
  const float uy = b[1] - a[1];
  const float vx = c[0] - a[0];
  const float vy = c[1] - a[1];
  const float area = ux * vy - uy * vx;
  if (std::abs(area) < 1.e-7f)
    return;

  const Triangle triangle{a, b, c, ux, uy, vx, vy, 1.f / area};
  const int x0 = std::max(
      0, static_cast<int>(std::ceil(std::min({a[0], b[0], c[0]}) - 0.5f)));
  const int y0 = std::max(
      0, static_cast<int>(std::ceil(std::min({a[1], b[1], c[1]}) - 0.5f)));
  const int x1 = std::min(
      raster.size - 1,
      static_cast<int>(std::floor(std::max({a[0], b[0], c[0]}) - 0.5f)));
  const int y1 = std::min(
      raster.size - 1,
      static_cast<int>(std::floor(std::max({a[1], b[1], c[1]}) - 0.5f)));
  for (int y = y0; y <= y1; ++y) {
    for (int x = x0; x <= x1; ++x) {
      write_sample(raster, triangle, face, x, y);
    }
  }
}
} // namespace

extern "C" void medusa_raster(int size, int face_count, const float *xyz,
                              const int *tri, int *hits, float *depth,
                              float *weights) {
  const Raster raster{size, hits, depth, weights};
  std::fill_n(hits, size * size, -1);
  std::fill_n(depth, size * size, -std::numeric_limits<float>::infinity());
  for (int face = 0; face < face_count; ++face) {
    const int *indices = tri + 3 * face;
    rasterize_triangle(raster, xyz + 3 * indices[0], xyz + 3 * indices[1],
                       xyz + 3 * indices[2], face);
  }
}
