// Applies the saved theme before the first paint. A file of its own, loaded without
// `defer`, because the Content-Security-Policy allows no inline scripts.
(function () {
  try {
    var p = localStorage.getItem('marreq-theme-preference');
    if (p !== 'light' && p !== 'dark' && p !== 'system') p = 'system';
    var dark =
      p === 'dark' ||
      (p === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches);
    document.documentElement.classList.toggle('dark', dark);
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  } catch (e) {
    document.documentElement.classList.add('dark');
    document.documentElement.dataset.theme = 'dark';
  }
})();
