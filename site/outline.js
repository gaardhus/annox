{
  const outline = document.querySelector(".doc-toc");
  const sections = Array.from(outline.querySelectorAll('a[href^="#"]'), (link) => ({
    link,
    heading: document.getElementById(decodeURIComponent(link.hash.slice(1))),
  })).filter(({ heading }) => heading);

  function activeSection() {
    const remaining = document.documentElement.scrollHeight - innerHeight - scrollY;
    // Keep an anchor jump on the selected heading, even when the next
    // subsection is nearby or the page cannot scroll any farther.
    const target = sections.find(({ heading }) => heading.matches(":target"));
    if (target) {
      const top = target.heading.getBoundingClientRect().top;
      const margin = parseFloat(getComputedStyle(target.heading).scrollMarginTop);
      if (Math.abs(top - margin) <= 1 || (remaining <= 1 && top >= 0)) return target;
    }
    if (remaining <= 1 && scrollY > 0) return sections.at(-1);

    // Move the reading line down as we approach the end so short sections
    // get a turn before the last heading reaches its final position.
    const lastTop = sections.at(-1).heading.getBoundingClientRect().top;
    const line = Math.max(Math.min(innerHeight / 3, 120), lastTop - 2 * remaining);
    return sections.findLast(({ heading }) => heading.getBoundingClientRect().top <= line);
  }

  let current;
  function updateOutline() {
    const active = activeSection();
    if (active?.link === current) return;
    current?.removeAttribute("aria-current");
    current = active?.link;
    if (!current) return;
    current.setAttribute("aria-current", "location");

    // Scroll only the sidebar, leaving the document's reading position intact.
    const item = current.getBoundingClientRect();
    const bounds = outline.getBoundingClientRect();
    if (item.top < bounds.top) outline.scrollTop += item.top - bounds.top;
    else if (item.bottom > bounds.bottom) outline.scrollTop += item.bottom - bounds.bottom;
  }

  if (sections.length) {
    addEventListener("scroll", updateOutline, { passive: true });
    addEventListener("hashchange", updateOutline);
    addEventListener("resize", updateOutline);
    new ResizeObserver(updateOutline).observe(document.querySelector(".doc"));
    updateOutline();
  }
}
