// Native-endian, private mesh stream from the Rust branding tool.
#include <cstdio>
#include <vector>
extern "C" void medusa_raster(int, int, const float *, const int *, int *,
                             float *, float *);
template <typename T> bool receive(std::vector<T> &v) {
  return fread(v.data(), sizeof(T), v.size(), stdin) == v.size();
}
template <typename T> bool send(const std::vector<T> &v) {
  return fwrite(v.data(), sizeof(T), v.size(), stdout) == v.size();
}
int main() {
  int n[3];
  if (fread(n, sizeof(int), 3, stdin) != 3 || n[0] < 1 || n[0] > 1536 ||
      n[1] < 1 || n[1] > 1000000 || n[2] < 1 || n[2] > 1000000)
    return 1;
  const int count = n[0] * n[0];
  std::vector<float> points(3 * n[1]), depth(count), weights(2 * count, 77.f);
  std::vector<int> faces(3 * n[2]), hits(count);
  if (!receive(points) || !receive(faces))
    return 1;
  for (int index : faces)
    if (index < 0 || index >= n[1])
      return 1;
  medusa_raster(n[0], n[2], points.data(), faces.data(), hits.data(),
                depth.data(), weights.data());
  return send(hits) && send(depth) && send(weights) ? 0 : 1;
}
