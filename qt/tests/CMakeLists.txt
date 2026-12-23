find_package(Qt6 REQUIRED COMPONENTS Test)

add_executable(aolib-qt-tests
    codec_test.cpp
    conformance_test.cpp
    hostile_test.cpp
    main.cpp
    registry.h
    vectors.cpp
    vectors.h)
target_include_directories(aolib-qt-tests PRIVATE ${CMAKE_CURRENT_SOURCE_DIR})
target_compile_definitions(aolib-qt-tests PRIVATE
    AOLIB_CONFORMANCE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/../../conformance")
target_link_libraries(aolib-qt-tests PRIVATE aolib-qt Qt6::Test)
set_target_properties(aolib-qt-tests PROPERTIES AUTOMOC ON)

add_test(NAME aolib-qt-tests COMMAND aolib-qt-tests)
