cmake_minimum_required(VERSION 3.21)
project(Fukidashi LANGUAGES CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_AUTOMOC ON)
find_package(Qt6 6.8 REQUIRED COMPONENTS Core Gui Qml Quick QuickControls2 Network Widgets Sql)
qt_add_executable(Fukidashi WIN32 main.cpp)
add_executable(project_search_smoke EXCLUDE_FROM_ALL project_search_smoke.cpp)
target_link_libraries(project_search_smoke PRIVATE Qt6::Core Qt6::Sql)
target_link_libraries(Fukidashi PRIVATE Qt6::Sql)
if(WIN32)
    target_link_libraries(Fukidashi PRIVATE crypt32)
    add_executable(key_smoke EXCLUDE_FROM_ALL key_smoke.cpp)
    target_link_libraries(key_smoke PRIVATE Qt6::Core Qt6::Sql crypt32)
endif()
target_link_libraries(Fukidashi PRIVATE Qt6::Core Qt6::Gui Qt6::Qml Qt6::Quick Qt6::QuickControls2 Qt6::Network Qt6::Widgets)
set(FUKIDASHI_CORE "" CACHE FILEPATH "Path to the built Rust desktop binary")
if(NOT EXISTS "${FUKIDASHI_CORE}")
    message(FATAL_ERROR "Set FUKIDASHI_CORE to the Rust fukidashi-desktop binary")
endif()
file(GLOB FUKIDASHI_QML CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/*.qml")
add_custom_command(TARGET Fukidashi POST_BUILD
    COMMAND ${CMAKE_COMMAND} -E make_directory "$<TARGET_FILE_DIR:Fukidashi>/ui"
    COMMAND ${CMAKE_COMMAND} -E copy_if_different ${FUKIDASHI_QML} "$<TARGET_FILE_DIR:Fukidashi>/ui"
    COMMAND ${CMAKE_COMMAND} -E copy_if_different "${CMAKE_CURRENT_SOURCE_DIR}/../assets/fukidashi.png" "$<TARGET_FILE_DIR:Fukidashi>/fukidashi.png"
    COMMAND ${CMAKE_COMMAND} -E copy_if_different "${FUKIDASHI_CORE}" "$<TARGET_FILE_DIR:Fukidashi>/fukidashi-core${CMAKE_EXECUTABLE_SUFFIX}"
    VERBATIM)

option(FUKIDASHI_TEST_DOWNLOADS "Test the pinned OCR packs in temporary directories" OFF)
if(FUKIDASHI_TEST_DOWNLOADS)
    enable_testing()
    add_executable(ocr_smoke ocr_smoke.cpp)
    target_link_libraries(ocr_smoke PRIVATE Qt6::Core Qt6::Network)
    foreach(pack en korean latin ja zh baberu comic-detector-v4 osd-script-detection ppocr-v5-text-detection lama-manga)
        add_test(NAME ocr_${pack} COMMAND ocr_smoke ${pack})
        set_tests_properties(ocr_${pack} PROPERTIES TIMEOUT 240)
    endforeach()
endif()

