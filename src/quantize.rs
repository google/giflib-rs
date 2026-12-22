#![forbid(unsafe_code)]
// Copyright (c) 1997-2025 Eric S. Raymond
// Copyright (c) 2026 Google LLC
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

//! Median-cut color quantization.
//!
//! Reimplementation of `quantize.c` from giflib — converts a 24-bit RGB image
//! into an indexed 8-bit image with an optimized color map.
//!
//! Based on: "Color Image Quantization for frame buffer Display", by
//! Paul Heckbert SIGGRAPH 1982 page 297-307.

use crate::c_types::{GifByteType, GifColorType};
use core::ffi::c_int;
use core::ops::Range;

const COLOR_ARRAY_SIZE: usize = 32768;
const BITS_PER_PRIM_COLOR: usize = 5;
const MAX_PRIM_COLOR: u16 = 0x1f;

#[inline]
fn color_index(r: u8, g: u8, b: u8) -> usize {
    ((r >> (8 - BITS_PER_PRIM_COLOR)) as usize) << (2 * BITS_PER_PRIM_COLOR)
        | ((g >> (8 - BITS_PER_PRIM_COLOR)) as usize) << BITS_PER_PRIM_COLOR
        | (b >> (8 - BITS_PER_PRIM_COLOR)) as usize
}

#[inline]
fn decode_rgb(idx: u16) -> [u8; 3] {
    [
        (idx >> (2 * BITS_PER_PRIM_COLOR)) as u8,
        ((idx >> BITS_PER_PRIM_COLOR) & MAX_PRIM_COLOR) as u8,
        (idx & MAX_PRIM_COLOR) as u8,
    ]
}

struct ColorSubdiv {
    rgb_min: [u8; 3],
    rgb_width: [u8; 3],
    count: i64,
    /// Contiguous range in `active_colors` belonging to this subdivision.
    range: Range<usize>,
}

/// Quantize a 24-bit RGB image into an indexed image with at most
/// `*color_map_size` colors.
///
/// This is a faithful, bug-for-bug reimplementation of the C
/// `GifQuantizeBuffer`. The algorithm uses median-cut quantization.
///
/// Returns `true` on success (`GIF_OK`), `false` on error (`GIF_ERROR`).
pub fn gif_quantize_buffer(
    width: u32,
    height: u32,
    color_map_size: &mut c_int,
    red_input: &[GifByteType],
    green_input: &[GifByteType],
    blue_input: &[GifByteType],
    output_buffer: &mut [GifByteType],
    output_color_map: &mut [GifColorType],
) -> bool {
    let num_pixels = (width as usize) * (height as usize);
    if num_pixels == 0 {
        // No colors sampled — nothing to quantize. Match C behavior: return OK
        // with empty color map.
        *color_map_size = 0;
        return true;
    }

    // Sample the colors and their distribution into the 15-bit RGB histogram.
    let mut counts = vec![0i64; COLOR_ARRAY_SIZE];
    let mut num_entries: usize = 0;
    for i in 0..num_pixels {
        let index = color_index(red_input[i], green_input[i], blue_input[i]);
        if counts[index] == 0 {
            num_entries += 1;
        }
        counts[index] += 1;
    }

    // Collect the non-empty color indices into a single flat buffer; each
    // subdivision owns a disjoint contiguous range within it.
    let mut active_colors: Vec<u16> = Vec::with_capacity(num_entries);
    for (i, &c) in counts.iter().enumerate() {
        if c > 0 {
            active_colors.push(i as u16);
        }
    }

    // Initialize subdivisions.
    let mut subdivs: [ColorSubdiv; 256] = [const {
        ColorSubdiv {
            rgb_min: [0, 0, 0],
            rgb_width: [255, 255, 255],
            count: 0,
            range: 0..0,
        }
    }; 256];

    subdivs[0].range = 0..active_colors.len();
    subdivs[0].count = (width as i64) * (height as i64);

    let mut new_color_map_size: usize = 1;

    subdiv_color_map(
        &mut subdivs,
        *color_map_size as usize,
        &mut new_color_map_size,
        &counts,
        &mut active_colors,
    );
    drop(counts);

    if new_color_map_size < *color_map_size as usize {
        // Clear rest of color map.
        for entry in
            output_color_map.iter_mut().take(*color_map_size as usize).skip(new_color_map_size)
        {
            entry.Red = 0;
            entry.Green = 0;
            entry.Blue = 0;
        }
    }

    // Average the colors in each entry to be the color to be used in the
    // output color map, and plug it into the output color map itself.
    let mut new_color_index = vec![0u8; COLOR_ARRAY_SIZE];
    for (i, subdiv) in subdivs.iter().take(new_color_map_size).enumerate() {
        let entries = &active_colors[subdiv.range.clone()];
        if !entries.is_empty() {
            let mut red: i64 = 0;
            let mut green: i64 = 0;
            let mut blue: i64 = 0;
            for &ci in entries {
                new_color_index[ci as usize] = i as u8;
                let rgb = decode_rgb(ci);
                red += rgb[0] as i64;
                green += rgb[1] as i64;
                blue += rgb[2] as i64;
            }
            let n = entries.len() as i64;
            output_color_map[i].Red = ((red << (8 - BITS_PER_PRIM_COLOR)) / n) as u8;
            output_color_map[i].Green = ((green << (8 - BITS_PER_PRIM_COLOR)) / n) as u8;
            output_color_map[i].Blue = ((blue << (8 - BITS_PER_PRIM_COLOR)) / n) as u8;
        }
    }

    // Finally scan the input buffer again and put the mapped index in the
    // output buffer.
    for i in 0..num_pixels {
        let index = color_index(red_input[i], green_input[i], blue_input[i]);
        output_buffer[i] = new_color_index[index];
    }

    *color_map_size = new_color_map_size as c_int;
    true
}

/// Recursively subdivide the RGB space using median cut until
/// `color_map_size` different cubes exist.
fn subdiv_color_map(
    subdivs: &mut [ColorSubdiv],
    color_map_size: usize,
    new_color_map_size: &mut usize,
    counts: &[i64],
    active_colors: &mut [u16],
) {
    while color_map_size > *new_color_map_size {
        // Find candidate for subdivision: the subdivision with the widest
        // dimension that has more than one entry.
        let mut max_size: i32 = -1;
        let mut index: usize = 0;
        let mut sort_rgb_axis: usize = 0;

        for (i, subdiv) in subdivs.iter().take(*new_color_map_size).enumerate() {
            if subdiv.range.len() <= 1 {
                continue;
            }
            for (j, &width) in subdiv.rgb_width.iter().enumerate() {
                if (width as i32) > max_size {
                    max_size = width as i32;
                    index = i;
                    sort_rgb_axis = j;
                }
            }
        }

        if max_size == -1 {
            return;
        }

        // Sort this subdivision's slice in place along the given axis and split
        // at the median. We sort on all three axes (primary + secondary +
        // tertiary) to avoid instability from qsort, matching the C behavior.
        let range = subdivs[index].range.clone();
        let slice = &mut active_colors[range.clone()];
        slice.sort_unstable_by_key(|&ci| {
            let rgb = decode_rgb(ci);
            [
                rgb[sort_rgb_axis],
                rgb[(sort_rgb_axis + 1) % 3],
                rgb[(sort_rgb_axis + 2) % 3],
            ]
        });

        // Now simply add the Counts until we have half of the Count,
        // leaving at least one entry in each half.
        let first_count = counts[slice[0] as usize];
        let mut sum = subdivs[index].count / 2 - first_count;
        let mut num_entries: usize = 1;
        let mut count: i64 = first_count;

        for &next_ci in &slice[1..slice.len() - 1] {
            let next_count = counts[next_ci as usize];
            sum -= next_count;
            if sum < 0 {
                break;
            }
            num_entries += 1;
            count += next_count;
        }

        // Save the values of the last color of the first half, and first of the
        // second half so we can update the bounding boxes later.
        let max_color =
            (decode_rgb(slice[num_entries - 1])[sort_rgb_axis] as u32) << (8 - BITS_PER_PRIM_COLOR);
        let min_color =
            (decode_rgb(slice[num_entries])[sort_rgb_axis] as u32) << (8 - BITS_PER_PRIM_COLOR);

        // Partition in place: second half goes to new_color_map_size.
        let mid = range.start + num_entries;
        let new_idx = *new_color_map_size;

        let parent_rgb_min = subdivs[index].rgb_min;
        let parent_rgb_width = subdivs[index].rgb_width;

        subdivs[index].range = range.start..mid;
        subdivs[new_idx].range = mid..range.end;
        // `SubdivColorMap` (quantize.c:312-313) incorrectly swaps the two counts here;
        // we replicate that quirk for bug-for-bug parity.
        subdivs[new_idx].count = count;
        subdivs[index].count -= count;

        subdivs[new_idx].rgb_min = parent_rgb_min;
        subdivs[new_idx].rgb_width = parent_rgb_width;
        subdivs[new_idx].rgb_width[sort_rgb_axis] = (parent_rgb_min[sort_rgb_axis] as u32
            + parent_rgb_width[sort_rgb_axis] as u32
            - min_color) as u8;
        subdivs[new_idx].rgb_min[sort_rgb_axis] = min_color as u8;

        subdivs[index].rgb_width[sort_rgb_axis] =
            (max_color - parent_rgb_min[sort_rgb_axis] as u32) as u8;

        *new_color_map_size += 1;
    }
}
