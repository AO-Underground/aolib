#pragma once

#include <QObject>

#include <functional>
#include <memory>
#include <vector>

// Every test class adds itself here, so one executable runs them all.
inline std::vector<std::function<std::unique_ptr<QObject>()>> &testFactories()
{
    static std::vector<std::function<std::unique_ptr<QObject>()>> factories;
    return factories;
}

template<class Test>
struct RegisterTest
{
    RegisterTest()
    {
        testFactories().push_back([] { return std::make_unique<Test>(); });
    }
};
