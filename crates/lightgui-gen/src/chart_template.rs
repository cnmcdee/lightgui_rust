// StockChart implementation template, emitted verbatim into every
// generated chart class. Extracted mechanically (byte-exact) from
// the R"FDCHART7(...)" raw literal in /opt/lightgui src/generator.cpp
// (HEAD eb0b5fc); `%CLASS%` is replaced with the widget class name.
// Do not hand-edit: re-extract if the C++ generator changes.

pub const CHART_TEMPLATE: &str = r#"
// ------------------------------------------------------------------
// StockChart implementation: candles + indicators (indicators.h),
// annotations (drawings.h), comparative series, price/percent scale,
// time axis, wheel zoom and drag pan. Emitted verbatim by the
// generator; %CLASS% is the widget's class name.
// ------------------------------------------------------------------

// Parse a Massive-format aggregates CSV (columns matched by header
// name); also captures the ticker from the first data row.
static bool parse_massive_csv(const std::string& path,
                              std::vector<%CLASS%::Candle>& rows,
                              std::string& ticker) {
    std::ifstream in(path);
    if (!in) return false;
    auto split = [](const std::string& line) {
        std::vector<std::string> fields;
        std::stringstream ss(line);
        std::string field;
        while (std::getline(ss, field, ',')) fields.push_back(field);
        return fields;
    };
    std::string header;
    if (!std::getline(in, header)) return false;
    auto cols = split(header);
    auto index_of = [&](const char* name) {
        for (size_t i = 0; i < cols.size(); ++i)
            if (cols[i] == name) return (int)i;
        return -1;
    };
    int io = index_of("open"), ih = index_of("high"),
        il = index_of("low"), ic = index_of("close"),
        it = index_of("window_start"), iv = index_of("volume"),
        ik = index_of("ticker");
    if (io < 0 || ih < 0 || il < 0 || ic < 0) return false;
    std::string line;
    while (std::getline(in, line)) {
        if (line.empty()) continue;
        auto fields = split(line);
        int need = std::max(std::max(io, ih), std::max(il, ic));
        if ((int)fields.size() <= need) continue;
        %CLASS%::Candle c;
        c.open = std::atof(fields[io].c_str());
        c.high = std::atof(fields[ih].c_str());
        c.low = std::atof(fields[il].c_str());
        c.close = std::atof(fields[ic].c_str());
        if (iv >= 0 && (int)fields.size() > iv)
            c.volume = std::atof(fields[iv].c_str());
        if (it >= 0 && (int)fields.size() > it)
            c.time = std::atoll(fields[it].c_str());
        if (c.high == 0 && c.low == 0 && c.close == 0) continue;
        if (ticker.empty() && ik >= 0 && (int)fields.size() > ik)
            ticker = fields[ik];
        rows.push_back(c);
    }
    return !rows.empty();
}

// Bottom-axis time labels are UTC (Massive window_start is epoch ns).
static void fmt_axis_time(long long ns, bool with_date, char* buf,
                          size_t n) {
    std::time_t t = (std::time_t)(ns / 1000000000LL);
    std::tm tmv;
    gmtime_r(&t, &tmv);
    std::strftime(buf, n, with_date ? "%m-%d %H:%M" : "%H:%M", &tmv);
}

// Mouse-tool ids (see set_draw_tool) that sketch a drawing: which
// fdw::Kind they create. Tools 2/3 (hline/vline) commit on click,
// 7 (text) asks for words, 11 erases, 12 selects/moves, 0 pans.
static bool tool_sketch_kind(int tool, fdw::Kind& k) {
    switch (tool) {
        case 1: k = fdw::Kind::Trend; return true;
        case 4: k = fdw::Kind::Rect; return true;
        case 5: k = fdw::Kind::Ellipse; return true;
        case 6: k = fdw::Kind::Arrow; return true;
        case 8: k = fdw::Kind::Fib; return true;
        case 9: k = fdw::Kind::Freehand; return true;
        case 10: k = fdw::Kind::Measure; return true;
    }
    return false;
}

bool %CLASS%::load_csv(const std::string& path) {
    std::vector<Candle> rows;
    std::string tick;
    if (!parse_massive_csv(path, rows, tick)) return false;
    candles_ = rows;
    if (!tick.empty()) ticker_ = tick;
    view_begin_ = -1;
    view_count_ = 0;
    if (widget_) gtk_widget_queue_draw(widget_);
    return true;
}

void %CLASS%::set_candles(const std::vector<Candle>& rows) {
    candles_ = rows;
    view_begin_ = -1;
    view_count_ = 0;
    if (widget_) gtk_widget_queue_draw(widget_);
}

bool %CLASS%::add_indicator(const std::string& spec) {
    auto ind = fdi::make_indicator(spec);
    if (!ind) return false;
    indicators_.push_back(std::move(ind));
    if (widget_) gtk_widget_queue_draw(widget_);
    return true;
}

void %CLASS%::clear_indicators() {
    indicators_.clear();
    if (widget_) gtk_widget_queue_draw(widget_);
}

void %CLASS%::set_scale_mode(int mode) {
    scale_mode_ = mode ? 1 : 0;
    if (widget_) gtk_widget_queue_draw(widget_);
}

// Close of a comparison series at-or-before time t (NaN if the series
// has not started yet) — series are aligned by timestamp, not index.
double %CLASS%::compare_close_at(const Compare& c, long long t) const {
    const double kNaN = std::numeric_limits<double>::quiet_NaN();
    if (c.rows.empty() || t < c.rows.front().time) return kNaN;
    size_t lo = 0, hi = c.rows.size();
    while (lo + 1 < hi) {
        size_t mid = (lo + hi) / 2;
        if (c.rows[mid].time <= t)
            lo = mid;
        else
            hi = mid;
    }
    return c.rows[lo].close;
}

// The comparison close that anchors the rebase for a window: the first
// close available inside it.
double %CLASS%::compare_base(const Compare& c, size_t begin,
                             size_t count) const {
    for (size_t i = begin; i < begin + count && i < candles_.size(); ++i) {
        double v = compare_close_at(c, candles_[i].time);
        if (v == v && v != 0) return v;
    }
    return std::numeric_limits<double>::quiet_NaN();
}

bool %CLASS%::add_compare(const std::string& path) {
    std::vector<Candle> rows;
    std::string tick;
    if (!parse_massive_csv(path, rows, tick)) return false;
    Compare c;
    c.name = tick.empty() ? path : tick;
    c.rows = rows;
    static const double kCols[][3] = {{0.90, 0.45, 0.05},
                                      {0.55, 0.20, 0.75},
                                      {0.00, 0.55, 0.60},
                                      {0.85, 0.20, 0.65},
                                      {0.35, 0.35, 0.35}};
    int i = (int)compares_.size() % 5;
    c.color = GdkRGBA{kCols[i][0], kCols[i][1], kCols[i][2], 1.0};
    compares_.push_back(c);
    if (widget_) gtk_widget_queue_draw(widget_);
    return true;
}

bool %CLASS%::add_drawing(const std::string& spec) {
    auto d = fdw::parse_spec(spec);
    if (!d) return false;
    drawings_.push_back(*d);
    if (widget_) gtk_widget_queue_draw(widget_);
    return true;
}

void %CLASS%::clear_drawings() {
    drawings_.clear();
    selected_ = -1;
    if (widget_) gtk_widget_queue_draw(widget_);
}

void %CLASS%::set_draw_tool(int tool) {
    tool_ = tool;
    if (widget_) gtk_widget_queue_draw(widget_);
}

size_t %CLASS%::visible_count() const {
    if (candles_.empty()) return 0;
    if (view_count_ > 0)
        return (size_t)std::min(view_count_, (double)candles_.size());
    return std::min((size_t)std::max(1, max_candles_), candles_.size());
}

size_t %CLASS%::visible_begin() const {
    if (candles_.empty()) return 0;
    if (view_count_ > 0) {
        double vb = view_begin_;
        if (vb < 0) vb = 0;
        if (vb + view_count_ > (double)candles_.size())
            vb = (double)candles_.size() - view_count_;
        return (size_t)vb;
    }
    return candles_.size() - visible_count();
}

// Zoom around a fractional position (0..1) across the plot: the bar
// under the cursor stays under the cursor.
void %CLASS%::zoom_at(double factor, double frac) {
    if (candles_.empty() || factor <= 0) return;
    if (view_count_ <= 0) {
        view_count_ = (double)visible_count();
        view_begin_ = (double)visible_begin();
    }
    frac = std::max(0.0, std::min(1.0, frac));
    double anchor = view_begin_ + frac * view_count_;
    double nc = std::round(std::min(std::max(view_count_ * factor, 5.0),
                                    (double)candles_.size()));
    double nb = std::round(anchor - frac * nc);
    if (nb < 0) nb = 0;
    if (nb + nc > (double)candles_.size())
        nb = (double)candles_.size() - nc;
    view_begin_ = nb;
    view_count_ = nc;
    if (widget_) gtk_widget_queue_draw(widget_);
}

void %CLASS%::reset_view() {
    view_begin_ = -1;
    view_count_ = 0;
    if (widget_) gtk_widget_queue_draw(widget_);
}

%CLASS%::Layout %CLASS%::layout(int width, int height) const {
    Layout L;
    for (auto& ind : indicators_)
        if (ind->kind() == fdi::PlotKind::Pane) ++L.panes;
    L.plot_w = std::max(10.0, width - L.axis_w);
    double total_h = std::max(10.0, height - L.axis_h);
    L.price_h = L.panes ? total_h * 0.66 : total_h;
    L.pane_h = L.panes ? (total_h - L.price_h) / L.panes : 0;
    if (candles_.empty()) return L;
    L.begin = visible_begin();
    L.count = visible_count();
    L.base = candles_[L.begin].close;
    if (L.base == 0) L.base = candles_[L.begin].open;
    L.lo = candles_[L.begin].low;
    L.hi = candles_[L.begin].high;
    for (size_t i = L.begin; i < L.begin + L.count; ++i) {
        L.lo = std::min(L.lo, candles_[i].low);
        L.hi = std::max(L.hi, candles_[i].high);
    }
    // Comparison series extend the range with their rebased values.
    for (const Compare& c : compares_) {
        double c0 = compare_base(c, L.begin, L.count);
        if (c0 != c0 || c0 == 0 || L.base == 0) continue;
        for (size_t i = L.begin; i < L.begin + L.count; ++i) {
            double v = compare_close_at(c, candles_[i].time);
            if (v == v) {
                double eq = L.base * v / c0;
                L.lo = std::min(L.lo, eq);
                L.hi = std::max(L.hi, eq);
            }
        }
    }
    if (L.hi - L.lo < 1e-9) L.hi = L.lo + 1;
    return L;
}

fdw::Map %CLASS%::current_map(const Layout& L) const {
    fdw::Map m;
    m.x = L.plot_x;
    m.y = L.plot_y + L.pad;
    m.w = L.plot_w;
    m.h = L.price_h - 2 * L.pad;
    m.begin = (double)L.begin;
    m.count = (double)L.count;
    m.lo = L.lo;
    m.hi = L.hi;
    return m;
}

gboolean %CLASS%::on_draw(GtkWidget* drawing, cairo_t* cr,
                          gpointer self) {
    auto* me = static_cast<%CLASS%*>(self);
#ifdef LIGHTGUI_EVENT_TRACE
    std::fprintf(stderr, "EVENT %CLASS% draw\n");
#endif
    int width = gtk_widget_get_allocated_width(drawing);
    int height = gtk_widget_get_allocated_height(drawing);
    cairo_set_source_rgb(cr, 1, 1, 1);
    cairo_paint(cr);
    const std::vector<Candle>& all = me->candles_;
    if (all.empty()) {
        cairo_set_source_rgb(cr, 0.4, 0.4, 0.4);
        cairo_move_to(cr, 8, 20);
        cairo_show_text(cr, "StockChart - no data");
        return FALSE;
    }
    Layout L = me->layout(width, height);
    const size_t begin = L.begin, n = L.count;
    const double lo = L.lo, hi = L.hi;
    auto y = [&](double v) {
        return L.plot_y + L.pad +
               (hi - v) / (hi - lo) * (L.price_h - 2 * L.pad);
    };
    double slot = L.plot_w / (double)n;

    // Horizontal gridlines + the value axis: prices, or percent
    // change from the first visible close when scale_mode_ == 1.
    {
        double raw = (hi - lo) / 5;
        double p10 = std::pow(10, std::floor(std::log10(raw)));
        double m = raw / p10;
        double step = (m < 1.5 ? 1 : m < 3.5 ? 2 : m < 7.5 ? 5 : 10) * p10;
        cairo_select_font_face(cr, "Sans", CAIRO_FONT_SLANT_NORMAL,
                               CAIRO_FONT_WEIGHT_NORMAL);
        cairo_set_font_size(cr, 9.5);
        for (double v = std::ceil(lo / step) * step; v <= hi; v += step) {
            double gy = y(v);
            cairo_set_source_rgba(cr, 0, 0, 0, 0.08);
            cairo_set_line_width(cr, 1);
            cairo_move_to(cr, L.plot_x, gy);
            cairo_line_to(cr, L.plot_x + L.plot_w, gy);
            cairo_stroke(cr);
            char buf[32];
            if (me->scale_mode_ == 1 && L.base > 0)
                std::snprintf(buf, sizeof buf, "%+.1f%%",
                              (v / L.base - 1) * 100);
            else
                std::snprintf(buf, sizeof buf, "%.2f", v);
            cairo_set_source_rgb(cr, 0.35, 0.35, 0.35);
            cairo_move_to(cr, L.plot_x + L.plot_w + 4, gy + 3);
            cairo_show_text(cr, buf);
        }
    }

    // Vertical gridlines + the bottom time axis (UTC; the date is
    // shown on the first tick and whenever the day changes).
    if (all[begin].time > 0) {
        static const long kSteps[] = {1,   2,   5,    10,   15,  30,
                                      60,  120, 240,  480,  960, 1920,
                                      3840, 7680};
        long want = std::max(1L, (long)n / 6);
        long step_b = kSteps[sizeof(kSteps) / sizeof(kSteps[0]) - 1];
        for (long s : kSteps)
            if (s >= want) {
                step_b = s;
                break;
            }
        cairo_select_font_face(cr, "Sans", CAIRO_FONT_SLANT_NORMAL,
                               CAIRO_FONT_WEIGHT_NORMAL);
        cairo_set_font_size(cr, 9.5);
        long long prev_day = -1;
        size_t first = (begin + (size_t)step_b - 1) / (size_t)step_b *
                       (size_t)step_b;
        for (size_t i = first; i < begin + n; i += (size_t)step_b) {
            double gx = L.plot_x + slot * (double)(i - begin) + slot / 2;
            cairo_set_source_rgba(cr, 0, 0, 0, 0.06);
            cairo_set_line_width(cr, 1);
            cairo_move_to(cr, gx, L.plot_y);
            cairo_line_to(cr, gx, L.plot_y + L.price_h);
            cairo_stroke(cr);
            long long day = all[i].time / 86400000000000LL;
            char buf[24];
            fmt_axis_time(all[i].time, prev_day < 0 || day != prev_day,
                          buf, sizeof buf);
            prev_day = day;
            cairo_text_extents_t te;
            cairo_text_extents(cr, buf, &te);
            double tx = std::max(
                0.0, std::min(gx - te.width / 2, (double)width - te.width));
            cairo_set_source_rgb(cr, 0.35, 0.35, 0.35);
            cairo_move_to(cr, tx, height - 5);
            cairo_show_text(cr, buf);
        }
        cairo_set_source_rgba(cr, 0, 0, 0, 0.25);
        cairo_set_line_width(cr, 1);
        cairo_move_to(cr, L.plot_x, height - L.axis_h + 0.5);
        cairo_line_to(cr, L.plot_x + L.plot_w, height - L.axis_h + 0.5);
        cairo_stroke(cr);
    }

    // Candles.
    double body_w = std::max(1.0, slot * 0.7);
    for (size_t k = 0; k < n; ++k) {
        const Candle& c = all[begin + k];
        const GdkRGBA& col = c.close >= c.open ? me->up_ : me->down_;
        double cx = L.plot_x + slot * (double)k + slot / 2;
        cairo_set_source_rgba(cr, col.red, col.green, col.blue, 1.0);
        cairo_set_line_width(cr, 1.0);
        cairo_move_to(cr, cx, y(c.high));
        cairo_line_to(cr, cx, y(c.low));
        cairo_stroke(cr);
        double y1 = y(std::max(c.open, c.close));
        double y2 = y(std::min(c.open, c.close));
        if (y2 - y1 < 1) y2 = y1 + 1;
        cairo_rectangle(cr, cx - body_w / 2, y1, body_w, y2 - y1);
        cairo_fill(cr);
    }

    // Comparative series: aligned by timestamp, rebased so they start
    // at this chart's first visible close, drawn as lines.
    for (const Compare& c : me->compares_) {
        double c0 = me->compare_base(c, begin, n);
        if (c0 != c0 || c0 == 0 || L.base == 0) continue;
        cairo_set_source_rgba(cr, c.color.red, c.color.green, c.color.blue,
                              1.0);
        cairo_set_line_width(cr, 1.5);
        bool started = false;
        for (size_t k = 0; k < n; ++k) {
            double v = me->compare_close_at(c, all[begin + k].time);
            if (v != v) {
                started = false;
                continue;
            }
            double eq = L.base * v / c0;
            double px = L.plot_x + slot * (double)k + slot / 2;
            if (!started) {
                cairo_move_to(cr, px, y(eq));
                started = true;
            } else {
                cairo_line_to(cr, px, y(eq));
            }
        }
        cairo_stroke(cr);
    }

    // Indicators (overlays share the price scale — in percent mode the
    // scale is affine in price, so the same lo/hi serves both).
    std::vector<fdi::Bar> bars(all.size());
    for (size_t i = 0; i < all.size(); ++i) {
        bars[i].open = all[i].open;
        bars[i].high = all[i].high;
        bars[i].low = all[i].low;
        bars[i].close = all[i].close;
        bars[i].volume = all[i].volume;
        bars[i].time = all[i].time;
    }
    int pane_idx = 0;
    for (auto& ind : me->indicators_) {
        fdi::PlotArea area;
        area.cr = cr;
        area.begin = begin;
        area.count = n;
        if (ind->kind() == fdi::PlotKind::Pane) {
            area.x = L.plot_x;
            area.y = L.price_h + pane_idx * L.pane_h + 10;
            area.w = L.plot_w;
            area.h = L.pane_h - 12;
            cairo_set_source_rgb(cr, 0.75, 0.75, 0.75);
            cairo_set_line_width(cr, 1);
            cairo_move_to(cr, L.plot_x, L.price_h + pane_idx * L.pane_h);
            cairo_line_to(cr, L.plot_x + L.plot_w,
                          L.price_h + pane_idx * L.pane_h);
            cairo_stroke(cr);
            cairo_set_source_rgb(cr, 0.35, 0.35, 0.35);
            cairo_move_to(cr, L.plot_x + 2,
                          L.price_h + pane_idx * L.pane_h + 9);
            cairo_show_text(cr, ind->name());
            ind->draw(area, bars);
            ++pane_idx;
        } else {
            area.x = L.plot_x;
            area.y = L.plot_y + L.pad;
            area.w = L.plot_w;
            area.h = L.price_h - 2 * L.pad;
            area.lo = lo;
            area.hi = hi;
            ind->draw(area, bars);
        }
    }

    // Annotations (data coordinates — resize/zoom safe).
    {
        fdw::Map map = me->current_map(L);
        for (size_t i = 0; i < me->drawings_.size(); ++i)
            fdw::draw(cr, map, me->drawings_[i],
                      (int)i == me->selected_);
        if (me->sketching_) fdw::draw(cr, map, me->sketch_);
    }

    // Legend: main ticker + last value, then comparison names.
    {
        cairo_select_font_face(cr, "Sans", CAIRO_FONT_SLANT_NORMAL,
                               CAIRO_FONT_WEIGHT_NORMAL);
        cairo_set_font_size(cr, 11);
        std::vector<std::pair<std::string, GdkRGBA>> entries;
        std::string main_name =
            me->ticker_.empty() ? std::string("MAIN") : me->ticker_;
        char lastbuf[48];
        double last = all[begin + n - 1].close;
        if (me->scale_mode_ == 1 && L.base > 0)
            std::snprintf(lastbuf, sizeof lastbuf, " %+.2f%%",
                          (last / L.base - 1) * 100);
        else
            std::snprintf(lastbuf, sizeof lastbuf, " %.2f", last);
        entries.push_back(
            {main_name + lastbuf, GdkRGBA{0.15, 0.15, 0.15, 1.0}});
        for (const Compare& c : me->compares_)
            entries.push_back({c.name, c.color});
        double tw = 0;
        for (auto& e : entries) {
            cairo_text_extents_t te;
            cairo_text_extents(cr, e.first.c_str(), &te);
            tw = std::max(tw, te.width);
        }
        cairo_set_source_rgba(cr, 1, 1, 1, 0.78);
        cairo_rectangle(cr, L.plot_x + 4, L.plot_y + 4, tw + 10,
                        (double)entries.size() * 14 + 6);
        cairo_fill(cr);
        double ly = L.plot_y + 15;
        for (auto& e : entries) {
            cairo_set_source_rgba(cr, e.second.red, e.second.green,
                                  e.second.blue, 1.0);
            cairo_move_to(cr, L.plot_x + 8, ly);
            cairo_show_text(cr, e.first.c_str());
            ly += 14;
        }
    }

    // Active-tool hint, right end of the time-axis strip.
    if (me->tool_ != 0) {
        static const char* kToolNames[] = {
            "", "trend", "hline", "vline", "rect", "ellipse", "arrow",
            "text", "fib", "freehand", "measure", "erase", "select"};
        char buf[64];
        std::snprintf(buf, sizeof buf, "tool: %s  (Esc = pan)",
                      (me->tool_ >= 1 && me->tool_ <= 12)
                          ? kToolNames[me->tool_]
                          : "?");
        cairo_select_font_face(cr, "Sans", CAIRO_FONT_SLANT_NORMAL,
                               CAIRO_FONT_WEIGHT_NORMAL);
        cairo_set_font_size(cr, 9.5);
        cairo_text_extents_t te;
        cairo_text_extents(cr, buf, &te);
        cairo_set_source_rgb(cr, 0.45, 0.45, 0.45);
        cairo_move_to(cr, std::max(0.0, (double)width - te.width - 4),
                      height - 5);
        cairo_show_text(cr, buf);
    }
    return FALSE;
}

gboolean %CLASS%::on_chart_scroll(GtkWidget* w, GdkEventScroll* ev,
                            gpointer self) {
    auto* me = static_cast<%CLASS%*>(self);
    if (me->candles_.empty()) return FALSE;
    Layout L = me->layout(gtk_widget_get_allocated_width(w),
                          gtk_widget_get_allocated_height(w));
    double frac = L.plot_w > 0 ? (ev->x - L.plot_x) / L.plot_w : 0.5;
    double factor;
    if (ev->direction == GDK_SCROLL_UP)
        factor = 0.8;
    else if (ev->direction == GDK_SCROLL_DOWN)
        factor = 1.25;
    else
        factor = ev->delta_y < 0 ? 0.8 : 1.25;  // smooth scrolling
    me->zoom_at(factor, frac);
    return TRUE;
}

gboolean %CLASS%::on_chart_press(GtkWidget* w, GdkEventButton* ev,
                           gpointer self) {
    auto* me = static_cast<%CLASS%*>(self);
    if (ev->button != 1 || me->candles_.empty()) return FALSE;
    gtk_widget_grab_focus(w);
    Layout L = me->layout(gtk_widget_get_allocated_width(w),
                          gtk_widget_get_allocated_height(w));
    fdw::Map map = me->current_map(L);
    double bar = map.bar_at(ev->x);
    double price = map.price_at(ev->y);
    fdw::Kind sk;
    if (me->tool_ == 0) {
        // No tool: drag pans the view.
        me->panning_ = true;
        me->pan_x_ = ev->x;
        if (me->view_count_ <= 0) {
            me->view_count_ = (double)me->visible_count();
            me->view_begin_ = (double)me->visible_begin();
        }
        me->pan_begin_ = me->view_begin_;
    } else if (me->tool_ == 2 || me->tool_ == 3) {
        fdw::Drawing d;
        d.kind = me->tool_ == 2 ? fdw::Kind::HLine : fdw::Kind::VLine;
        d.pts = {{bar, price}};
        me->drawings_.push_back(d);
        me->selected_ = (int)me->drawings_.size() - 1;
    } else if (me->tool_ == 7) {
        // Text label: ask for the words, then anchor them here.
        GtkWidget* top = gtk_widget_get_toplevel(w);
        GtkWidget* dlg = gtk_dialog_new_with_buttons(
            "Annotation text",
            GTK_IS_WINDOW(top) ? GTK_WINDOW(top) : nullptr,
            GTK_DIALOG_MODAL, "_OK", GTK_RESPONSE_OK, "_Cancel",
            GTK_RESPONSE_CANCEL, nullptr);
        GtkWidget* entry = gtk_entry_new();
        gtk_container_add(
            GTK_CONTAINER(gtk_dialog_get_content_area(GTK_DIALOG(dlg))),
            entry);
        gtk_widget_show_all(dlg);
        if (gtk_dialog_run(GTK_DIALOG(dlg)) == GTK_RESPONSE_OK) {
            const char* txt = gtk_entry_get_text(GTK_ENTRY(entry));
            if (txt && *txt) {
                fdw::Drawing d;
                d.kind = fdw::Kind::Text;
                d.pts = {{bar, price}};
                d.text = txt;
                me->drawings_.push_back(d);
                me->selected_ = (int)me->drawings_.size() - 1;
            }
        }
        gtk_widget_destroy(dlg);
    } else if (me->tool_ == 11) {
        for (int i = (int)me->drawings_.size() - 1; i >= 0; --i)
            if (fdw::hit_test(map, me->drawings_[i], ev->x, ev->y)) {
                me->drawings_.erase(me->drawings_.begin() + i);
                me->selected_ = -1;
                break;
            }
    } else if (me->tool_ == 12) {
        me->selected_ = -1;
        for (int i = (int)me->drawings_.size() - 1; i >= 0; --i)
            if (fdw::hit_test(map, me->drawings_[i], ev->x, ev->y)) {
                me->selected_ = i;
                break;
            }
        if (me->selected_ >= 0) {
            me->moving_ = true;
            me->last_bar_ = bar;
            me->last_price_ = price;
        }
    } else if (tool_sketch_kind(me->tool_, sk)) {
        me->sketch_ = fdw::Drawing();
        me->sketch_.kind = sk;
        me->sketch_.pts = {{bar, price}};
        me->sketching_ = true;
    }
    gtk_widget_queue_draw(w);
    return TRUE;
}

gboolean %CLASS%::on_chart_motion(GtkWidget* w, GdkEventMotion* ev,
                            gpointer self) {
    auto* me = static_cast<%CLASS%*>(self);
    if (me->candles_.empty()) return FALSE;
    Layout L = me->layout(gtk_widget_get_allocated_width(w),
                          gtk_widget_get_allocated_height(w));
    fdw::Map map = me->current_map(L);
    if (me->panning_) {
        double slot = L.plot_w / std::max(1.0, me->view_count_);
        double nb = std::round(me->pan_begin_ - (ev->x - me->pan_x_) / slot);
        double maxb = (double)me->candles_.size() - me->view_count_;
        if (nb < 0) nb = 0;
        if (nb > maxb) nb = maxb;
        me->view_begin_ = nb;
        gtk_widget_queue_draw(w);
        return TRUE;
    }
    if (me->moving_ && me->selected_ >= 0 &&
        me->selected_ < (int)me->drawings_.size()) {
        double bar = map.bar_at(ev->x), price = map.price_at(ev->y);
        fdw::move(me->drawings_[me->selected_], bar - me->last_bar_,
                  price - me->last_price_);
        me->last_bar_ = bar;
        me->last_price_ = price;
        gtk_widget_queue_draw(w);
        return TRUE;
    }
    if (me->sketching_) {
        fdw::Anchor a{map.bar_at(ev->x), map.price_at(ev->y)};
        if (me->sketch_.kind == fdw::Kind::Freehand) {
            const fdw::Anchor& last = me->sketch_.pts.back();
            double dx = map.px(a.bar) - map.px(last.bar);
            double dy = map.py(a.price) - map.py(last.price);
            if (dx * dx + dy * dy >= 9) me->sketch_.pts.push_back(a);
        } else if (me->sketch_.pts.size() == 1) {
            me->sketch_.pts.push_back(a);
        } else {
            me->sketch_.pts[1] = a;
        }
        gtk_widget_queue_draw(w);
        return TRUE;
    }
    return FALSE;
}

gboolean %CLASS%::on_chart_release(GtkWidget* w, GdkEventButton* ev,
                             gpointer self) {
    auto* me = static_cast<%CLASS%*>(self);
    if (ev->button != 1) return FALSE;
    if (me->panning_) {
        me->panning_ = false;
        return TRUE;
    }
    if (me->moving_) {
        me->moving_ = false;
        return TRUE;
    }
    if (me->sketching_) {
        me->sketching_ = false;
        bool ok = me->sketch_.pts.size() >= 2 &&
                  (me->sketch_.kind == fdw::Kind::Freehand ||
                   me->sketch_.pts[0].bar != me->sketch_.pts[1].bar ||
                   me->sketch_.pts[0].price != me->sketch_.pts[1].price);
        if (ok) {
            me->drawings_.push_back(me->sketch_);
            me->selected_ = (int)me->drawings_.size() - 1;
        }
        gtk_widget_queue_draw(w);
        return TRUE;
    }
    return FALSE;
}

gboolean %CLASS%::on_chart_key(GtkWidget*, GdkEventKey* ev, gpointer self) {
    auto* me = static_cast<%CLASS%*>(self);
    int tool = -1;
    switch (ev->keyval) {
        case GDK_KEY_Escape:
            me->tool_ = 0;
            me->selected_ = -1;
            break;
        case GDK_KEY_t: case GDK_KEY_T: tool = 1; break;
        case GDK_KEY_h: case GDK_KEY_H: tool = 2; break;
        case GDK_KEY_v: case GDK_KEY_V: tool = 3; break;
        case GDK_KEY_r: case GDK_KEY_R: tool = 4; break;
        case GDK_KEY_l: case GDK_KEY_L: tool = 5; break;
        case GDK_KEY_a: case GDK_KEY_A: tool = 6; break;
        case GDK_KEY_x: case GDK_KEY_X: tool = 7; break;
        case GDK_KEY_f: case GDK_KEY_F: tool = 8; break;
        case GDK_KEY_d: case GDK_KEY_D: tool = 9; break;
        case GDK_KEY_m: case GDK_KEY_M: tool = 10; break;
        case GDK_KEY_e: case GDK_KEY_E: tool = 11; break;
        case GDK_KEY_s: case GDK_KEY_S: tool = 12; break;
        case GDK_KEY_Delete:
        case GDK_KEY_KP_Delete:
        case GDK_KEY_BackSpace:
            if (me->selected_ >= 0 &&
                me->selected_ < (int)me->drawings_.size()) {
                me->drawings_.erase(me->drawings_.begin() + me->selected_);
                me->selected_ = -1;
            }
            break;
        default:
            return FALSE;
    }
    if (tool >= 0) me->tool_ = tool;
    if (me->widget_) gtk_widget_queue_draw(me->widget_);
    return TRUE;
}
"#;

/// The StockChart method block for widget class `cls`.
pub fn chart_methods(cls: &str) -> String {
    CHART_TEMPLATE.replace("%CLASS%", cls)
}
