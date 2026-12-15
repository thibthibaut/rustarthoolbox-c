# The atb library is the Rust crate at the repository root, built by cargo.
# Only a static library is produced (BUILD_SHARED_LIBS is ignored).
find_program(CARGO cargo REQUIRED)

string(TOLOWER "${CMAKE_BUILD_TYPE}" _atb_build_type)
if(_atb_build_type STREQUAL "debug")
  set(_atb_cargo_profile dev)
  set(_atb_cargo_dir debug)
else()
  set(_atb_cargo_profile release)
  set(_atb_cargo_dir release)
endif()

set(_atb_cargo_target_dir ${CMAKE_BINARY_DIR}/cargo)
set(_atb_rust_lib
  ${_atb_cargo_target_dir}/${_atb_cargo_dir}/${CMAKE_STATIC_LIBRARY_PREFIX}rustarthoolbox_c${CMAKE_STATIC_LIBRARY_SUFFIX}
)

# Always run: cargo decides itself whether anything needs rebuilding.
add_custom_target(${PROJECT_NAME}_cargo
  COMMAND ${CARGO} build --profile ${_atb_cargo_profile}
          --target-dir ${_atb_cargo_target_dir}
  WORKING_DIRECTORY ${PROJECT_SOURCE_DIR}
  BYPRODUCTS ${_atb_rust_lib}
  USES_TERMINAL
)

add_library(${PROJECT_NAME} STATIC IMPORTED GLOBAL)
add_dependencies(${PROJECT_NAME} ${PROJECT_NAME}_cargo)
set_target_properties(${PROJECT_NAME} PROPERTIES
  IMPORTED_LOCATION ${_atb_rust_lib}
)
target_include_directories(${PROJECT_NAME}
  INTERFACE
  ${PROJECT_SOURCE_DIR}/include
  ${PROJECT_BINARY_DIR}/include
)
target_compile_features(${PROJECT_NAME} INTERFACE c_std_11)
# From `cargo rustc -- --print native-static-libs`
if(NOT APPLE)
  target_link_libraries(${PROJECT_NAME} INTERFACE pthread dl m)
endif()

add_library(${PROJECT_NAME}::${PROJECT_NAME} ALIAS ${PROJECT_NAME})

install(FILES ${_atb_rust_lib} DESTINATION ${CMAKE_INSTALL_LIBDIR})

add_executable(${PROJECT_NAME}-print-version print-version.c)

target_link_libraries(${PROJECT_NAME}-print-version
  PRIVATE
  ${PROJECT_NAME}::${PROJECT_NAME}
)
