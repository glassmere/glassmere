//! The core's cursors and resize edges, as winit names them.

use winit::window::CursorIcon;

/// The way winit names an edge, and the cursor that shows it.
pub(crate) fn direction(edge: glassmere_core::ResizeEdge) -> winit::window::ResizeDirection {
    use glassmere_core::ResizeEdge as Edge;
    use winit::window::ResizeDirection as Direction;
    match edge {
        Edge::North => Direction::North,
        Edge::South => Direction::South,
        Edge::East => Direction::East,
        Edge::West => Direction::West,
        Edge::NorthEast => Direction::NorthEast,
        Edge::NorthWest => Direction::NorthWest,
        Edge::SouthEast => Direction::SouthEast,
        Edge::SouthWest => Direction::SouthWest,
    }
}

/// The system's pointer for what `Context::cursor` chose.
pub(crate) fn cursor_icon(cursor: glassmere_core::Cursor) -> CursorIcon {
    use glassmere_core::Cursor;
    match cursor {
        Cursor::Default => CursorIcon::Default,
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::Text => CursorIcon::Text,
        Cursor::Crosshair => CursorIcon::Crosshair,
        Cursor::Move => CursorIcon::Move,
        Cursor::Grab => CursorIcon::Grab,
        Cursor::Grabbing => CursorIcon::Grabbing,
        Cursor::NotAllowed => CursorIcon::NotAllowed,
        Cursor::Help => CursorIcon::Help,
        Cursor::Wait => CursorIcon::Wait,
        Cursor::ColResize => CursorIcon::ColResize,
        Cursor::RowResize => CursorIcon::RowResize,
    }
}

pub(crate) fn resize_cursor(edge: glassmere_core::ResizeEdge) -> CursorIcon {
    use glassmere_core::ResizeEdge as Edge;
    match edge {
        Edge::North => CursorIcon::NResize,
        Edge::South => CursorIcon::SResize,
        Edge::East => CursorIcon::EResize,
        Edge::West => CursorIcon::WResize,
        Edge::NorthEast => CursorIcon::NeResize,
        Edge::NorthWest => CursorIcon::NwResize,
        Edge::SouthEast => CursorIcon::SeResize,
        Edge::SouthWest => CursorIcon::SwResize,
    }
}
