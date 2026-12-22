/* oxc-coverage-instrument HTML reporter, wall-time section.
 *
 * Only pages with sampled functions load this file. It adds sort buttons to
 * the table header and connects the function filter and the hot toggle.
 * Without it the table still shows every row, hottest first.
 */
(function () {
  'use strict';

  function boot() {
    var table = document.getElementById('wt-table');
    var controls = document.querySelector('.wt-controls');
    if (!table || !controls) { return; }
    initSort(table);
    initFilter(table, controls);
    controls.hidden = false;
  }

  // ---------- Sort ------------------------------------------------------
  function initSort(table) {
    var headers = Array.prototype.slice.call(table.tHead.rows[0].cells);
    headers.forEach(function (header, column) {
      if (!header.hasAttribute('data-sortable')) { return; }
      var button = document.createElement('button');
      button.type = 'button';
      button.className = 'wt-sort';
      button.textContent = header.textContent;
      header.textContent = '';
      header.appendChild(button);
      button.addEventListener('click', function () {
        var current = header.getAttribute('aria-sort');
        // Names read best from A, measurements from the largest value.
        var first = column === 0 ? 'ascending' : 'descending';
        var second = column === 0 ? 'descending' : 'ascending';
        headers.forEach(function (other) { other.removeAttribute('aria-sort'); });
        header.setAttribute('aria-sort', current === first ? second : first);
        sortRows(table.tBodies[0], column, header.getAttribute('aria-sort') === 'ascending');
      });
    });
  }

  function sortRows(tbody, column, ascending) {
    var rows = Array.prototype.slice.call(tbody.rows);
    var sign = ascending ? 1 : -1;
    rows.sort(function (a, b) {
      if (column === 0) { return sign * nameOf(a).localeCompare(nameOf(b)); }
      return sign * (valueOf(a, column) - valueOf(b, column));
    });
    rows.forEach(function (row) { tbody.appendChild(row); });
  }

  function valueOf(row, column) {
    return Number(row.cells[column].getAttribute('data-sort'));
  }

  function nameOf(row) {
    return row.querySelector('.wt-name').textContent;
  }

  // ---------- Filter ----------------------------------------------------
  function initFilter(table, controls) {
    var input = document.getElementById('wt-filter');
    var hotOnly = document.getElementById('wt-hot-only');
    var count = document.getElementById('wt-count');
    var rows = Array.prototype.slice.call(table.tBodies[0].rows);

    function apply() {
      var query = input.value.trim().toLowerCase();
      var hot = hotOnly !== null && hotOnly.getAttribute('aria-pressed') === 'true';
      var shown = 0;
      rows.forEach(function (row) {
        var text = nameOf(row) + ' ' + row.querySelector('.wt-loc').textContent;
        var match = text.toLowerCase().indexOf(query) !== -1 &&
          (!hot || row.hasAttribute('data-hot'));
        row.hidden = !match;
        if (match) { shown++; }
      });
      if (query === '' && !hot) { count.textContent = ''; }
      else if (shown === 0) { count.textContent = 'No functions match. Clear the filter to see all rows.'; }
      else { count.textContent = shown + ' of ' + rows.length + ' functions shown'; }
    }

    input.addEventListener('input', apply);
    input.addEventListener('keydown', function (event) {
      if (event.key === 'Escape') {
        input.value = '';
        apply();
      }
    });
    if (hotOnly) {
      hotOnly.addEventListener('click', function () {
        hotOnly.setAttribute('aria-pressed',
          String(hotOnly.getAttribute('aria-pressed') !== 'true'));
        apply();
      });
    }
    // A browser can restore the input value on reload or history navigation.
    apply();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot);
  } else {
    boot();
  }
}());
