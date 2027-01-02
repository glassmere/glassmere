//! The builder methods of `Style`: the presets and one setter per property.
//! `setter!` writes the plain ones, so it is defined here, ahead of its use.

use super::engine::Finite;
use super::*;

macro_rules! setter {
    ($name:ident, $field:ident, $type:ty, $doc:literal $(,)?) => {
        #[doc = $doc]
        pub fn $name(mut self, value: $type) -> Self {
            self.$field = value;
            self
        }
    };
    ($name:ident, $field:ident, $type:ty, some, $doc:literal $(,)?) => {
        #[doc = $doc]
        pub fn $name(mut self, value: $type) -> Self {
            self.$field = Some(value);
            self
        }
    };
    ($name:ident, $field:ident, $type:ty, boxed, $doc:literal $(,)?) => {
        #[doc = $doc]
        pub fn $name(mut self, value: $type) -> Self {
            self.$field = Some(Box::new(value));
            self
        }
    };
}

impl Style {
    /// Forces the direction paragraphs inside start in.
    pub fn base_direction(mut self, direction: Direction) -> Self {
        self.base_direction = Some(direction);
        self
    }

    /// Sets a ramp of colours painted over the `background` and under the
    /// background image.
    pub fn gradient(mut self, gradient: Gradient) -> Self {
        self.gradient = Some(Box::new(gradient));
        self
    }

    /// Sets a shadow behind the node, or inside its edges for an inset one; see
    /// [`Shadow`].
    pub fn shadow(mut self, shadow: Shadow) -> Self {
        self.shadow = Some(Box::new(shadow));
        self
    }

    /// A container that lays its children out as `display: flex` does in CSS,
    /// for someone who knows how that behaves: no gap between children
    /// (`gap` 0, where the default is 12), children that shrink when they do
    /// not fit (`shrink` 1, where the default lets them overflow), and
    /// children that stretch across the other axis (`align_items` stretch,
    /// where the default keeps their own size). Everything else is the default,
    /// and is set with the same methods:
    /// `Style::web().width(Length::Px(200.0)).padding(8.0)`.
    ///
    /// The `shrink` is the container's own, as a child of a flex container
    /// has `flex-shrink: 1` in CSS: give it to each child that should give way
    /// (`child.shrink(1.0)`), or build the children from `Style::web()` too.
    pub fn web() -> Self {
        Self {
            gap: 0.0,
            shrink: 1.0,
            align_items: Align::Stretch,
            ..Self::default()
        }
    }

    /// Padding 12 and radius 8, in logical pixels: the style `Ui::button` gives
    /// a button by default. Its colours come from the theme.
    pub fn button() -> Self {
        Self {
            padding: 12.0,
            radius: 8.0,
            ..Self::default()
        }
    }

    /// Padding 6, radius 8 and a minimum height of 44, in logical pixels, with
    /// the content centred: the style a check box, a radio button and a switch
    /// take by default. What they draw, a box, a circle or a track, sits 6 px
    /// from the edge of their box, which is as far as a focus ring (2 px) and
    /// the space between it and the control or its label (4 px) need, so one
    /// lines up with a button beside or above it; the 44 px keep the target a
    /// finger can hit that `Style::button`'s padding gave them. Its colours
    /// come from the theme.
    pub fn toggle() -> Self {
        Self {
            padding: 6.0,
            radius: 8.0,
            min_height: Length::Px(44.0),
            align_items: Align::Center,
            ..Self::default()
        }
    }

    setter!(
        width,
        width,
        Length,
        "Sets the width: logical pixels, a fraction of the parent's width (see `Length::Percent`), or `Auto`.",
    );
    setter!(
        height,
        height,
        Length,
        "Sets the height: logical pixels, a fraction of the parent's height (see `Length::Percent`), or `Auto`.",
    );
    setter!(
        min_width,
        min_width,
        Length,
        "Sets the smallest width the node may take. `Auto` sets no minimum.",
    );
    setter!(
        max_width,
        max_width,
        Length,
        "Sets the largest width the node may take. `Auto` sets no limit.",
    );
    setter!(
        min_height,
        min_height,
        Length,
        "Sets the smallest height the node may take. `Auto` sets no minimum.",
    );
    setter!(
        max_height,
        max_height,
        Length,
        "Sets the largest height the node may take. `Auto` sets no limit.",
    );
    setter!(
        aspect_ratio,
        aspect_ratio,
        f32,
        some,
        "Sets the ratio of width to height. With only one of the two sizes set, the other follows from it. A value that is not finite and positive is ignored.",
    );
    setter!(
        background_image,
        background_image,
        crate::BackgroundImage,
        boxed,
        "Sets an image painted over the background colour and under the content; see [`BackgroundImage`](crate::BackgroundImage)."
    );
    setter!(
        padding,
        padding,
        f32,
        "Sets the padding on all four sides, in logical pixels."
    );
    setter!(
        padding_sides,
        padding_sides,
        Edges,
        some,
        "Sets the padding per side, in logical pixels, for a node that holds other nodes; a label, button, field, scroll view or list ignores it and keeps `padding`.",
    );
    /// The same margin on every side.
    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = Edges::all(margin);
        self
    }
    /// An automatic margin on these sides, which take the room left over.
    pub fn margin_auto_edges(mut self, edges: AutoEdges) -> Self {
        self.margin_auto = edges;
        self
    }
    /// An automatic margin on the left: in a left-to-right row, the child goes
    /// to the end.
    pub fn margin_left_auto(mut self) -> Self {
        self.margin_auto.left = true;
        self
    }
    /// An automatic margin on the right: in a left-to-right row, what follows
    /// goes to the end.
    pub fn margin_right_auto(mut self) -> Self {
        self.margin_auto.right = true;
        self
    }
    /// An automatic margin on the top.
    pub fn margin_top_auto(mut self) -> Self {
        self.margin_auto.top = true;
        self
    }
    /// An automatic margin on the bottom.
    pub fn margin_bottom_auto(mut self) -> Self {
        self.margin_auto.bottom = true;
        self
    }
    /// Automatic margins left and right, as `margin: 0 auto`: the child is
    /// centred across a column, and in a row it takes the room left over.
    pub fn margin_x_auto(mut self) -> Self {
        self.margin_auto.left = true;
        self.margin_auto.right = true;
        self
    }
    /// Automatic margins on top and bottom: the child is centred across a row.
    pub fn margin_y_auto(mut self) -> Self {
        self.margin_auto.top = true;
        self.margin_auto.bottom = true;
        self
    }
    /// A margin per side.
    pub fn margin_edges(mut self, margin: Edges) -> Self {
        self.margin = margin;
        self
    }
    /// The border's width, in logical pixels; its colour is `border_color`.
    pub fn border(mut self, width: f32) -> Self {
        self.border = width;
        self
    }
    setter!(
        border_color,
        border_color,
        Color,
        some,
        "Sets the border's colour. Without one the border is drawn in the theme's `track` colour.",
    );
    setter!(
        border_sides,
        border_sides,
        Edges,
        some,
        "Sets the border's width per side, in logical pixels, for a node that holds other nodes; a side of 0 draws nothing.",
    );

    /// How far the content starts inside the box: `padding` and `border`,
    /// which both take room. A negative `padding` or `border` counts as 0, as
    /// one that is not finite does. It does not see `padding_sides` or
    /// `border_sides`.
    #[must_use]
    pub fn inset(&self) -> f32 {
        self.padding.finite().max(0.0) + self.border.finite().max(0.0)
    }
    /// Sets the gap between rows and between columns. It replaces any
    /// [`row_gap`](Self::row_gap) or [`column_gap`](Self::column_gap) set
    /// before it, so set it first and override one axis after:
    /// `.gap(8.0).row_gap(4.0)`.
    pub fn gap(mut self, value: f32) -> Self {
        self.gap = value;
        self.row_gap = None;
        self.column_gap = None;
        self
    }
    setter!(
        row_gap,
        row_gap,
        f32,
        some,
        "Sets the room between rows, in logical pixels, in place of `gap`.",
    );
    setter!(
        column_gap,
        column_gap,
        f32,
        some,
        "Sets the room between columns, in logical pixels, in place of `gap`.",
    );
    setter!(
        grow,
        grow,
        f32,
        "Sets the flex grow factor: the share of the room left along the main axis that the node takes, relative to its siblings' factors. 0 takes none.",
    );
    setter!(
        wrap_items,
        wrap_items,
        bool,
        "Starts a new line when the next child does not fit along the main axis, as `flex-wrap: wrap` does.",
    );
    setter!(
        reverse,
        reverse,
        bool,
        "Lays the children out from the end of the main axis, as `row-reverse` and `column-reverse` do. The focus order is unchanged.",
    );
    setter!(
        basis,
        basis,
        Length,
        "Sets the size along the main axis that `grow` and `shrink` start from; it wins over `width` (`height` in a column).",
    );
    /// `flex: factor` as CSS has it: grows by `factor`, shrinks, and starts
    /// from a basis of 0, so that children sharing a row each take a share of
    /// the whole space by their factor, whatever is in them.
    pub fn flex(mut self, factor: f32) -> Self {
        self.grow = factor;
        self.shrink = 1.0;
        self.basis = Length::Px(0.0);
        self
    }
    setter!(
        shrink,
        shrink,
        f32,
        "Sets the flex shrink factor: how much the node gives way when children do not fit along the main axis, in proportion to its factor and its size, as in CSS. 0, the default, never shrinks.",
    );
    setter!(
        radius,
        radius,
        f32,
        "Sets the corner radius, in logical pixels."
    );
    setter!(
        radius_corners,
        radius_corners,
        Corners,
        boxed,
        "Sets a corner radius for each corner, in logical pixels, which replaces `radius`: `Corners::top(8.0)` rounds the top two and leaves the bottom two square."
    );
    setter!(
        align_items,
        align_items,
        Align,
        "Sets how children are placed across the cross axis."
    );
    setter!(
        justify_content,
        justify_content,
        Justify,
        "Sets how children are distributed along the main axis.",
    );
    setter!(
        align_content,
        align_content,
        Justify,
        some,
        "Sets how the lines of a wrapping container share the room left across it, and where a control puts its text across a taller box.",
    );
    setter!(
        align_self,
        align_self,
        Align,
        some,
        "Sets this node's own cross-axis placement, overriding the parent's `align_items`.",
    );
    setter!(
        justify_self,
        justify_self,
        Align,
        some,
        "Sets this node's alignment along the inline (horizontal) axis inside its grid cell, where `Start` is the side the reading direction starts from. Grid items only.",
    );
    setter!(
        columns,
        columns,
        Vec<Track>,
        "Sets the explicit column tracks of a grid."
    );
    setter!(
        rows,
        rows,
        Vec<Track>,
        "Sets the explicit row tracks of a grid."
    );
    setter!(
        auto_columns,
        auto_columns,
        Vec<Track>,
        "Sets the sizes of columns the grid creates for items beyond its explicit ones.",
    );
    setter!(
        auto_rows,
        auto_rows,
        Vec<Track>,
        "Sets the sizes of rows the grid creates for items beyond its explicit ones.",
    );
    setter!(
        auto_flow,
        auto_flow,
        AutoFlow,
        "Sets how a grid places children that have no `area`."
    );
    /// Declares the named areas of a grid, one string per row.
    pub fn areas<I>(mut self, rows: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        self.areas = rows.into_iter().map(Into::into).collect();
        self
    }
    setter!(
        area,
        area,
        GridArea,
        some,
        "Places a grid item explicitly, by lines and spans, instead of by auto-flow.",
    );
    setter!(
        area_name,
        area_name,
        String,
        some,
        "Places a grid item in the named area of its parent's `areas`, which wins over `area`.",
    );
    setter!(
        wrap,
        wrap,
        TextWrap,
        "Sets whether text wraps at the width of its box (`Word`) or breaks only at line breaks in the text (`None`)."
    );
    setter!(
        text_decoration,
        text_decoration,
        TextDecoration,
        "Sets an underline or a line through the middle for a single line of text that does not wrap.",
    );
    setter!(
        text_overflow,
        text_overflow,
        TextOverflow,
        "Sets what a single line of text wider than its box shows of the rest: it is cut, or ended with an ellipsis.",
    );
    setter!(
        opacity,
        opacity,
        f32,
        "Sets the opacity of the node and everything in it, from 0.0 (invisible) to 1.0.",
    );
    setter!(
        transform,
        transform,
        Transform,
        "Sets a visual-only transform about the node's centre; layout and hit testing do not change.",
    );
    setter!(
        transition,
        transition,
        Transition,
        boxed,
        "Sets the transition that eases changes of the node's background, foreground, radius, opacity and transform.",
    );
    setter!(
        layout_transition,
        layout_transition,
        Transition,
        boxed,
        "Sets the transition that eases the node from its previous position and size when layout moves or resizes it.",
    );
    setter!(
        enter,
        enter,
        Effect,
        boxed,
        "Sets the effect played when the node first appears."
    );
    setter!(
        exit,
        exit,
        Effect,
        boxed,
        "Sets the effect played after the node is removed."
    );
    setter!(
        animation,
        animation,
        Animation,
        boxed,
        "Sets a keyframe animation that starts when the node appears.",
    );
    setter!(
        direction,
        direction,
        Direction,
        some,
        "Sets the reading direction of the node and what is inside it.",
    );
    setter!(
        blocks_pointer,
        blocks_pointer,
        bool,
        "Sets whether the node takes the pointer wherever it is, so that clicks and hovers do not reach what lies under it.",
    );
    /// See [`Style::offset_end`].
    pub fn offset_end(mut self, right: f32, bottom: f32) -> Self {
        self.offset_end = Some((right, bottom));
        self
    }
    setter!(
        z_index,
        z_index,
        i32,
        "Sets where the node stands among overlapping siblings: higher values are painted later and hit first. 0 by default.",
    );
    setter!(
        scroll_fade,
        scroll_fade,
        ScrollFade,
        boxed,
        "Fades what the node scrolls at each edge that hides more of it.",
    );

    /// Takes the node out of flow and places its top-left corner `x` and `y`
    /// logical pixels from the parent's top-left corner.
    pub fn offset(mut self, x: f32, y: f32) -> Self {
        self.offset = Some((x, y));
        self
    }
    /// Draws this node's focus ring as `ring` says instead of the theme's.
    pub fn focus_ring(mut self, ring: FocusRing) -> Self {
        self.focus_ring = Some(ring);
        self
    }
    /// Draws no focus ring on this node: it sets `focus_ring` to
    /// [`FocusRing::NONE`].
    pub fn no_focus_ring(mut self) -> Self {
        self.focus_ring = Some(FocusRing::NONE);
        self
    }
    /// Takes the node out of the focus order and stops a click from
    /// focusing it, when `focusable` is false.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }
    /// The pointer shown over this node, and over what is inside it that
    /// sets no cursor of its own.
    pub fn cursor(mut self, cursor: Cursor) -> Self {
        self.cursor = Some(cursor);
        self
    }
    setter!(
        background,
        background,
        Color,
        some,
        "Sets the background colour."
    );
    setter!(
        accent_color,
        accent_color,
        Color,
        some,
        "Sets the colour of what shows the widget's state: the fill of a checked box, a slider or a bar, the bar of a selected row. Not inherited; see the field."
    );
    setter!(
        foreground,
        foreground,
        Color,
        some,
        "Sets the text colour, inherited by what is inside.",
    );
    setter!(
        font_size,
        font_size,
        f32,
        some,
        "Sets the text size in logical pixels, inherited by what is inside.",
    );
    setter!(
        font_family,
        font_family,
        FontFamily,
        some,
        "Sets the font family, inherited by what is inside.",
    );
    setter!(
        font_weight,
        font_weight,
        u16,
        some,
        "Sets the font weight on the usual 100 to 900 scale (400 regular, 700 bold), inherited by what is inside.",
    );
    setter!(
        italic,
        italic,
        bool,
        some,
        "Sets whether text is italic, inherited by what is inside.",
    );
    setter!(
        text_align,
        text_align,
        TextAlign,
        some,
        "Sets where lines of text sit between the edges of the box, inherited by what is inside.",
    );
    setter!(
        hidden,
        hidden,
        bool,
        "Hides the node and its subtree without changing the layout: nothing is drawn, hit or focused.",
    );
    setter!(
        unclipped,
        unclipped,
        bool,
        "Lets what is inside be drawn and hit past the edge of the box.",
    );
    setter!(
        line_height,
        line_height,
        f32,
        some,
        "Sets the height of a line of text as a multiple of the font size, inherited by what is inside.",
    );
    setter!(
        letter_spacing,
        letter_spacing,
        f32,
        some,
        "Sets extra advance after every character in logical pixels, inherited by what is inside; negative tightens.",
    );

    fn state(mut self, apply: impl FnOnce(&mut StateStyles)) -> Self {
        apply(self.states.get_or_insert_with(Default::default));
        self
    }
    /// Sets what changes while the pointer is over the node, if it is enabled.
    /// It repaints and does not lay out again. A plain container is never
    /// hovered; see [`StateStyles::hover`].
    pub fn on_hover(self, paint: Paint) -> Self {
        self.state(|states| states.hover = paint)
    }
    /// Sets what changes while the node is held down by the pointer, a touch or
    /// the keyboard, if it is enabled. It repaints and does not lay out again.
    pub fn on_pressed(self, paint: Paint) -> Self {
        self.state(|states| states.pressed = paint)
    }
    /// Sets what changes while the node has focus. It repaints and does not
    /// lay out again.
    pub fn on_focused(self, paint: Paint) -> Self {
        self.state(|states| states.focused = paint)
    }
    /// Sets what changes while the node is disabled. It repaints and does not
    /// lay out again.
    pub fn on_disabled(self, paint: Paint) -> Self {
        self.state(|states| states.disabled = paint)
    }
}
