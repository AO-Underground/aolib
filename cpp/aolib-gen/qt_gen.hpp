// The Qt binding's output of aolib-gen.

#pragma once

#include <filesystem>

#include "spec_model.hpp"

// Writes the generated headers and sources of qt/ below `qt_dir`.
void emit_qt(const gen::Model& model, const std::filesystem::path& qt_dir);
